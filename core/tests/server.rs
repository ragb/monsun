//! Against a real Music Assistant, with a player that makes no sound. Runs only when
//! MONSUN_TEST_SERVER, MONSUN_TEST_USER and MONSUN_TEST_PASSWORD are set. The server
//! should be a throwaway one, with some music in its library: the test plays it.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use monsun_core::library::{Entry, Query, Source};
use monsun_core::model::{Fade, FadeLength, Item, MediaType, PlayState, Player, Queue, QueueItem};
use monsun_core::order::Order;
use monsun_core::player::{self, LocalPlayer, Settings, Status};
use monsun_core::session::{Session, Update};
use monsun_core::{api, auth, library};
use serde_json::json;

async fn until<T>(what: &str, mut check: impl AsyncFnMut() -> Option<T>) -> T {
    for _ in 0..100 {
        if let Some(found) = check().await {
            return found;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    panic!("timed out waiting for {what}");
}

#[test]
fn sign_in_browse_and_play() {
    let var = |name: &str| std::env::var(name).ok();
    let (Some(server), Some(user), Some(password)) = (
        var("MONSUN_TEST_SERVER"),
        var("MONSUN_TEST_USER"),
        var("MONSUN_TEST_PASSWORD"),
    ) else {
        eprintln!("skipped: no test server");
        return;
    };
    let _ = tracing_subscriber::fmt()
        .with_env_filter("monsun=debug,sendspin=info")
        .try_init();
    let server = api::normalize_server_url(&server).unwrap();
    let data = std::env::temp_dir().join(format!("monsun-test-{}", std::process::id()));

    monsun_core::rt().block_on(async {
        // Signing in.
        let connection = api::connect(&server).await.unwrap();
        let providers = auth::providers(&connection.client).await.unwrap();
        assert!(providers.iter().any(|p| !p.in_browser), "{providers:?}");
        assert!(
            auth::password(&connection.client, &user, "wrong")
                .await
                .is_err()
        );
        let token = auth::password(&connection.client, &user, &password)
            .await
            .unwrap();
        drop(connection);

        // A bad token ends the session; a good one connects and brings events.
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let bad = Session::start(server.clone(), "nonsense".into(), move |u| drop(tx.send(u)));
        loop {
            match rx.recv().await.unwrap() {
                Update::SignInExpired => break,
                Update::Connecting => {}
                other => panic!("{other:?}"),
            }
        }
        drop(bad);
        let events = Arc::new(Mutex::new(Vec::new()));
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let seen = Arc::clone(&events);
        let _session = Session::start(server.clone(), token.clone(), move |update| match update {
            Update::Event(e) => seen.lock().unwrap().push(e.name),
            other => drop(tx.send(other)),
        });
        let client = loop {
            match rx.recv().await.unwrap() {
                Update::Connected {
                    client,
                    server_id,
                    user_name,
                    ..
                } => {
                    assert!(!server_id.is_empty() && !user_name.is_empty());
                    break client;
                }
                Update::Connecting => {}
                other => panic!("{other:?}"),
            }
        };

        // Browsing: every place opens, and what it holds opens too.
        // And comes in every order offered for it, with the same rows, or filtered.
        let list = async |source: &Source| {
            let read = async |order| {
                let listing =
                    library::list(&client, source, &Query::sorted(order), 0, library::PAGE).await;
                listing.unwrap_or_else(|e| panic!("{source:?} {order:?}: {e}"))
            };
            let usual = read(source.orders().first().copied().unwrap_or(Order::Own)).await;
            for order in source.orders() {
                assert_eq!(
                    read(*order).await.entries.len(),
                    usual.entries.len(),
                    "{source:?} {order:?}"
                );
            }
            if source.filters() {
                let query = Query {
                    filter: "nothing has this".into(),
                    ..Query::sorted(source.orders().first().copied().unwrap_or(Order::Own))
                };
                let left = library::list(&client, source, &query, 0, library::PAGE).await;
                assert_eq!(
                    left.unwrap_or_else(|e| panic!("{source:?}: {e}")).entries,
                    [],
                    "{source:?}"
                );
            }
            usual
        };
        let of_kind = async |kind| {
            let listing = list(&Source::Library {
                kind,
                favorites: false,
            })
            .await;
            let items: Vec<Item> = listing
                .entries
                .iter()
                .filter_map(Entry::item)
                .cloned()
                .collect();
            items
        };
        let tracks = of_kind(MediaType::Track).await;
        assert!(!tracks.is_empty(), "the test server needs music");
        for source in [
            Source::Discover,
            Source::Favorites,
            Source::RecentlyPlayed,
            Source::InProgress,
            Source::Browse(None),
        ] {
            list(&source).await;
        }
        for kind in [
            MediaType::Artist,
            MediaType::Album,
            MediaType::Playlist,
            MediaType::Radio,
            MediaType::Podcast,
            MediaType::Audiobook,
            MediaType::Genre,
        ] {
            for item in of_kind(kind).await.into_iter().take(2) {
                list(&Source::Inside(Box::new(item))).await;
            }
        }
        let shelves = async |source| list(&source).await.shelves.unwrap_or_default();
        for shelf in shelves(Source::Discover).await {
            if let Some(Entry::Link { source, .. }) = shelf.entries.last() {
                list(source).await;
            }
        }
        let artist = Box::new(of_kind(MediaType::Artist).await.remove(0));
        for source in [
            Source::ArtistTracks(artist.clone()),
            Source::TopTracks(artist.clone()),
            Source::SimilarArtists(artist),
        ] {
            list(&source).await;
        }
        let album = of_kind(MediaType::Album).await.remove(0);
        assert!(
            !list(&Source::Inside(Box::new(album.clone())))
                .await
                .entries
                .is_empty()
        );
        let folders = list(&Source::Browse(None)).await;
        for folder in folders.entries.iter().filter_map(Entry::item) {
            list(&Source::Browse(folder.path.clone())).await;
        }
        let search = Source::Search {
            text: tracks[0].name.clone(),
            kind: None,
        };
        assert!(
            shelves(search)
                .await
                .iter()
                .flat_map(|s| &s.entries)
                .any(|e| e.item().is_some_and(|i| i.name == tracks[0].name))
        );

        // This computer becomes a player.
        let status = Arc::new(Mutex::new(Vec::new()));
        let volumes = Arc::new(Mutex::new(Vec::new()));
        let (s, v) = (Arc::clone(&status), Arc::clone(&volumes));
        let local = LocalPlayer::start(
            Settings {
                server: server.clone(),
                token,
                name: "Monsun test".into(),
                device: None,
                volume: 40,
                muted: false,
                static_delay_ms: 0,
                data_dir: data.clone(),
                silent: true,
            },
            move |now| s.lock().unwrap().push(now),
            move |now| v.lock().unwrap().push(now.volume),
        );
        let player = async || {
            let id = player::client_id(&data)?;
            let players = client.call("players/all", json!({})).await.unwrap();
            let players: Vec<Player> = players
                .as_array()?
                .iter()
                .filter_map(Player::parse)
                .collect();
            players
                .into_iter()
                .find(|p| p.id == id || p.protocols.contains(&id))
        };
        let mine = until("the player to appear", async || {
            player().await.filter(|p| p.available)
        })
        .await;
        assert_eq!(mine.name, "Monsun test");
        assert_eq!(mine.volume, Some(40));
        assert!(!mine.hidden && !mine.needs_setup, "{mine:?}");

        // Playing an album.
        let play = json!({ "queue_id": mine.id, "media": album.uri, "option": "replace" });
        client.call("player_queues/play_media", play).await.unwrap();
        until("the music", async || {
            status
                .lock()
                .unwrap()
                .iter()
                .any(|s| matches!(s, Status::Playing(_)))
                .then_some(())
        })
        .await;
        let playing = until("the state", async || {
            player()
                .await
                .filter(|p| p.state == PlayState::Playing && p.title.is_some())
        })
        .await;
        eprintln!(
            "playing {:?}, {:?}",
            playing.now_playing(),
            status.lock().unwrap()
        );
        let queue = client
            .call(
                "player_queues/get_active_queue",
                json!({ "player_id": mine.id }),
            )
            .await
            .unwrap();
        let queue = Queue::parse(&queue).unwrap();
        assert!(queue.count >= 2 && queue.current.is_some(), "{queue:?}");
        let items = client
            .call(
                "player_queues/items",
                json!({ "queue_id": queue.id, "limit": 10, "offset": 0 }),
            )
            .await
            .unwrap();
        assert_eq!(
            items
                .as_array()
                .unwrap()
                .iter()
                .filter_map(QueueItem::parse)
                .count(),
            queue.count
        );

        // Crossfade, and what its settings offer.
        assert!(queue.can_crossfade && !queue.crossfade, "{queue:?}");
        for on in [true, false] {
            let args = json!({ "queue_id": queue.id, "crossfade_enabled": on });
            client.call("player_queues/crossfade", args).await.unwrap();
            until("crossfade", async || {
                let queue = client
                    .call("player_queues/get", json!({ "queue_id": queue.id }))
                    .await
                    .ok()?;
                (Queue::parse(&queue)?.crossfade == on).then_some(())
            })
            .await;
        }
        let own = client
            .call("config/player_queues/get", json!({ "queue_id": queue.id }))
            .await
            .unwrap();
        assert_eq!(Fade::parse(&own), Some(Fade::Global));
        assert!(Fade::choices(&own).contains(&Fade::Standard));
        let all = client
            .call("config/core/get", json!({ "domain": "player_queues" }))
            .await
            .unwrap();
        assert!(Fade::parse(&all).is_some());
        assert!(FadeLength::parse(&all).is_some());

        client
            .call(
                "players/cmd/volume_set",
                json!({ "player_id": mine.id, "volume_level": 25 }),
            )
            .await
            .unwrap();
        until("the volume", async || {
            volumes.lock().unwrap().contains(&25).then_some(())
        })
        .await;
        client
            .call("players/cmd/next", json!({ "player_id": mine.id }))
            .await
            .unwrap();
        until("the next track", async || {
            player()
                .await
                .filter(|p| p.title.is_some() && p.title != playing.title)
        })
        .await;
        client
            .call(
                "players/cmd/seek",
                json!({ "player_id": mine.id, "position": 30 }),
            )
            .await
            .unwrap();
        until("the seek", async || {
            player()
                .await
                .filter(|p| p.position.seconds(p.state) >= 29.0)
        })
        .await;
        client
            .call("players/cmd/stop", json!({ "player_id": mine.id }))
            .await
            .unwrap();
        until("silence", async || {
            (status.lock().unwrap().last() == Some(&Status::Ready)).then_some(())
        })
        .await;
        assert!(events.lock().unwrap().iter().any(|n| n == "queue_updated"));

        // Leaving takes the player off the server.
        local.stop();
        assert_eq!(status.lock().unwrap().last(), Some(&Status::Stopped));
        until("the player to go", async || {
            player().await.is_none_or(|p| !p.available).then_some(())
        })
        .await;
    });
    let _ = std::fs::remove_dir_all(data);
}
