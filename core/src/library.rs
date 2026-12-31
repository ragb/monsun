//! What can be browsed: the places music is listed, and reading them.

use serde_json::{Value, json};

use crate::api::{ApiError, Client};
use crate::i18n::Marked;
use crate::model::{Item, MediaType};
use crate::order::Order;
use crate::rows::Rows;

/// Rows asked for at a time.
pub const PAGE: usize = 200;

/// Somewhere that lists things.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    /// The start screen, which has lists of its own.
    Home,
    /// The rows of recommendations.
    Discover,
    Row {
        provider: String,
        item_id: String,
    },
    /// What the library has of a kind.
    Library {
        kind: MediaType,
        favorites: bool,
    },
    Favorites,
    RecentlyPlayed,
    InProgress,
    /// A provider's own folders; `None` is the list of providers.
    Browse(Option<String>),
    Search {
        text: String,
        kind: Option<MediaType>,
    },
    /// The contents of an artist, album, playlist, podcast or genre.
    Inside(Box<Item>),
    ArtistTracks(Box<Item>),
    TopTracks(Box<Item>),
    SimilarArtists(Box<Item>),
    SimilarTracks(Box<Item>),
    /// Items that came along with something else.
    Given(Vec<Item>),
}

impl Source {
    /// Whether it lists things of different kinds, so each row says what it is.
    pub fn mixed(&self) -> bool {
        match self {
            Self::Search { kind, .. } => kind.is_none(),
            Self::Row { .. }
            | Self::RecentlyPlayed
            | Self::InProgress
            | Self::Browse(_)
            | Self::Given(_) => true,
            _ => false,
        }
    }

    /// The playlist it shows, if the user can take tracks out of it.
    pub fn editable_playlist(&self) -> Option<&Item> {
        match self {
            Self::Inside(item)
                if item.kind == MediaType::Playlist && item.editable && item.in_library() =>
            {
                Some(item)
            }
            _ => None,
        }
    }

    /// Whether the server can leave out the rows without some text.
    pub fn filters(&self) -> bool {
        match self {
            Self::Library { .. } | Self::ArtistTracks(_) | Self::Browse(_) => true,
            Self::Inside(item) => !matches!(item.kind, MediaType::Genre | MediaType::Album),
            _ => false,
        }
    }

    pub fn has_episodes(&self) -> bool {
        matches!(self, Self::Inside(item) if item.kind == MediaType::Podcast)
    }

    /// The album or playlist it shows, which playing one of its tracks goes on through.
    pub fn plays_on(&self) -> Option<&Item> {
        match self {
            Self::Inside(item) if matches!(item.kind, MediaType::Album | MediaType::Playlist) => {
                Some(item)
            }
            _ => None,
        }
    }
}

/// Which rows of a source to read, and in what order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Query {
    pub order: Order,
    /// Only rows with this text, if there is any.
    pub filter: String,
    /// Without the episodes that were played to the end.
    pub hide_played: bool,
}

impl Query {
    pub const fn sorted(order: Order) -> Self {
        Self {
            order,
            filter: String::new(),
            hide_played: false,
        }
    }

    fn ask(&self, source: &Source, args: &mut Value) {
        self.order.ask(source, args);
        if !self.filter.is_empty() {
            args["search"] = self.filter.as_str().into();
        }
        if self.hide_played && source.has_episodes() {
            args["fully_played"] = false.into();
        }
    }
}

/// A row: something to play or open, or a way to another list.
#[derive(Debug, Clone, PartialEq)]
// Nearly all rows are items, so boxing them would save nothing.
#[allow(clippy::large_enum_variant)]
pub enum Entry {
    Item(Item),
    Link { title: String, source: Source },
}

impl Entry {
    pub fn label(&self, rows: &Rows, mixed: bool) -> String {
        match self {
            Self::Item(item) => rows.item(item, mixed),
            Self::Link { title, .. } => title.clone(),
        }
    }

    pub fn item(&self) -> Option<&Item> {
        match self {
            Self::Item(item) => Some(item),
            Self::Link { .. } => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Listing {
    pub entries: Vec<Entry>,
    /// Where the next page starts, if there may be one.
    pub next: Option<usize>,
}

impl Listing {
    pub fn whole(entries: Vec<Entry>) -> Self {
        Self {
            entries,
            next: None,
        }
    }

    /// A page the server cut at `limit` rows, which may have more after it.
    fn page(value: &Value, offset: usize, limit: usize) -> Self {
        let received = value.as_array().map_or(0, Vec::len);
        // Browsing starts with a way back up, which the app has already.
        let items = Item::parse_list(value)
            .into_iter()
            .filter(|i| i.name != "..");
        Self {
            entries: items.map(Entry::Item).collect(),
            next: (received >= limit).then_some(offset + received),
        }
    }
}

const FAVORITE_KINDS: [(MediaType, Marked); 7] = [
    (MediaType::Track, mark!("Favorite tracks")),
    (MediaType::Artist, mark!("Favorite artists")),
    (MediaType::Album, mark!("Favorite albums")),
    (MediaType::Playlist, mark!("Favorite playlists")),
    (MediaType::Radio, mark!("Favorite radio stations")),
    (MediaType::Podcast, mark!("Favorite podcasts")),
    (MediaType::Audiobook, mark!("Favorite audiobooks")),
];

/// The server's name for a kind's commands: "music/<this>/library_items".
const fn collection(kind: MediaType) -> Option<&'static str> {
    Some(match kind {
        MediaType::Artist => "artists",
        MediaType::Album => "albums",
        MediaType::Track => "tracks",
        MediaType::Playlist => "playlists",
        MediaType::Radio => "radios",
        MediaType::Podcast => "podcasts",
        MediaType::Audiobook => "audiobooks",
        MediaType::Genre => "genres",
        _ => return None,
    })
}

fn link(title: &str, source: Source) -> Entry {
    Entry::Link {
        title: title.to_owned(),
        source,
    }
}

/// Items under a heading, on the start screen.
#[derive(Debug, Clone, PartialEq)]
pub struct Shelf {
    pub title: String,
    /// Some of them, and last the way to all of them.
    pub entries: Vec<Entry>,
}

/// The ways into the library.
pub fn library() -> Vec<(&'static str, Source)> {
    let library = |title, kind| {
        let favorites = false;
        (title, Source::Library { kind, favorites })
    };
    vec![
        library(tr!("Artists"), MediaType::Artist),
        library(tr!("Albums"), MediaType::Album),
        library(tr!("Tracks"), MediaType::Track),
        library(tr!("Radio stations"), MediaType::Radio),
        library(tr!("Podcasts"), MediaType::Podcast),
        library(tr!("Audiobooks"), MediaType::Audiobook),
        library(tr!("Genres"), MediaType::Genre),
        (tr!("Favorites"), Source::Favorites),
    ]
}

/// How many items each of the start screen's shelves has.
const SHELF: usize = 12;
/// How many groups of recommendations the start screen has.
const SHELVES: usize = 10;
/// The groups the start screen shows by itself.
const HOME_ELSEWHERE: [&str; 2] = ["in_progress", "recently_played"];

/// `entries` cut to a shelf, or `None` if there are none.
fn shelf(title: String, mut entries: Vec<Entry>, all: Source) -> Option<Shelf> {
    if entries.is_empty() {
        return None;
    }
    if entries.len() >= SHELF {
        entries.truncate(SHELF);
        entries.push(link(&title, all));
    }
    Some(Shelf { title, entries })
}

/// What the user can go on listening to: the unfinished first, then what was played last.
pub async fn going_on(client: &Client) -> Result<Vec<Shelf>, ApiError> {
    let args = json!({ "limit": SHELF });
    let (unfinished, played) = futures_util::try_join!(
        client.call("music/in_progress_items", args.clone()),
        client.call("music/recently_played_items", args),
    )?;
    let shelves = [
        shelf(
            tr!("Continue listening").into(),
            items(&unfinished),
            Source::InProgress,
        ),
        shelf(
            tr!("Recently played").into(),
            items(&played),
            Source::RecentlyPlayed,
        ),
    ];
    Ok(shelves.into_iter().flatten().collect())
}

/// The groups of recommendations, those the server puts forward first.
pub async fn discover(client: &Client) -> Result<Vec<Shelf>, ApiError> {
    let groups = client.call("music/recommendations", json!({})).await?;
    let forward =
        |row: &&Value| row.get("enabled_by_default").and_then(Value::as_bool) == Some(true);
    let (first, rest): (Vec<&Value>, Vec<&Value>) =
        groups.as_array().into_iter().flatten().partition(forward);
    let groups: Vec<Value> = first.into_iter().chain(rest).cloned().collect();
    let elsewhere = |source: &Source| matches!(source, Source::Row { item_id, .. } if HOME_ELSEWHERE.contains(&item_id.as_str()));
    let groups = parse_rows(&json!(groups), true)
        .into_iter()
        .filter_map(|entry| match entry {
            Entry::Link { title, source } if !elsewhere(&source) => Some((title, source)),
            _ => None,
        });
    let read = groups.take(SHELVES).map(|(title, source)| async move {
        let listing = list(client, &source, &Query::sorted(Order::Own), 0, SHELF).await;
        // One that can't be read leaves the others.
        shelf(title, listing.unwrap_or_default().entries, source)
    });
    Ok(futures_util::future::join_all(read)
        .await
        .into_iter()
        .flatten()
        .collect())
}

/// The playlists in the library, by name.
pub async fn playlists(client: &Client) -> Result<Vec<Item>, ApiError> {
    let source = Source::Library {
        kind: MediaType::Playlist,
        favorites: false,
    };
    let listing = list(client, &source, &Query::sorted(Order::Name), 0, PAGE).await?;
    Ok(listing
        .entries
        .iter()
        .filter_map(|e| e.item().cloned())
        .collect())
}

/// An album with all the server knows of it. What names it elsewhere may have only the name.
pub async fn album(client: &Client, item: &Item) -> Result<Item, ApiError> {
    let args = json!({ "item_id": item.item_id, "provider_instance_id_or_domain": item.provider });
    let answer = client.call("music/albums/get", args).await?;
    Ok(Item::parse(&answer).unwrap_or_else(|| item.clone()))
}

fn items(value: &Value) -> Vec<Entry> {
    Item::parse_list(value)
        .into_iter()
        .map(Entry::Item)
        .collect()
}

/// Where each letter starts in a long list sorted by name: "A" to "Z", and "#" for the rest.
/// Empty where the server doesn't say.
pub async fn letters(client: &Client, source: &Source, query: &Query) -> Vec<(char, usize)> {
    let Source::Library {
        kind: kind @ (MediaType::Artist | MediaType::Album | MediaType::Track),
        favorites,
    } = source
    else {
        return Vec::new();
    };
    let (Some(name), true) = (collection(*kind), query.filter.is_empty()) else {
        return Vec::new();
    };
    let mut args = json!({});
    query.ask(source, &mut args);
    if *favorites {
        args["favorite"] = true.into();
    }
    // Only a shortcut, and older servers don't have it.
    let answer = client
        .call(&format!("music/{name}/letter_index"), args)
        .await
        .unwrap_or_default();
    let read = |row: &Value| {
        Some((
            row.get("letter")?.as_str()?.chars().next()?,
            usize::try_from(row.get("offset")?.as_u64()?).ok()?,
        ))
    };
    answer
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(read)
        .collect()
}

/// Reads `limit` rows of `source`, starting at row `offset`.
pub async fn list(
    client: &Client,
    source: &Source,
    query: &Query,
    offset: usize,
    limit: usize,
) -> Result<Listing, ApiError> {
    // The arguments that name an item, with any others.
    let of = |item: &Item, more: Value| {
        let mut args =
            json!({ "item_id": item.item_id, "provider_instance_id_or_domain": item.provider });
        if let (Some(args), Value::Object(more)) = (args.as_object_mut(), more) {
            args.extend(more);
        }
        args
    };
    let page = json!({ "limit": limit, "offset": offset });
    // The same for lists that can be sorted and filtered.
    let mut sorted = page.clone();
    query.ask(source, &mut sorted);
    Ok(match source {
        Source::Home => Listing::default(),
        Source::Discover => {
            let rows = client.call("music/recommendations", json!({})).await?;
            Listing::whole(parse_rows(&rows, true))
        }
        Source::Row { provider, item_id } => {
            let args = json!({ "provider": provider, "item_id": item_id });
            Listing::whole(items(
                &client.call("music/recommendations/items", args).await?,
            ))
        }
        Source::Library { kind, favorites } => {
            let Some(name) = collection(*kind) else {
                return Ok(Listing::default());
            };
            let mut args = sorted;
            if *favorites {
                args["favorite"] = true.into();
            }
            Listing::page(
                &client
                    .call(&format!("music/{name}/library_items"), args)
                    .await?,
                offset,
                limit,
            )
        }
        Source::Favorites => Listing::whole(
            FAVORITE_KINDS
                .iter()
                .map(|(kind, title)| {
                    link(
                        title.text(),
                        Source::Library {
                            kind: *kind,
                            favorites: true,
                        },
                    )
                })
                .collect(),
        ),
        Source::RecentlyPlayed => Listing::whole(items(
            &client
                .call("music/recently_played_items", json!({ "limit": 100 }))
                .await?,
        )),
        Source::InProgress => Listing::whole(items(
            &client
                .call("music/in_progress_items", json!({ "limit": 100 }))
                .await?,
        )),
        Source::Browse(path) => {
            let mut args = sorted;
            args["path"] = path.clone().into();
            Listing::page(&client.call("music/browse", args).await?, offset, limit)
        }
        Source::Search { text, kind } => {
            let mut args =
                json!({ "search_query": text, "limit": if kind.is_some() { 100 } else { 25 } });
            if let Some(kind) = kind {
                args["media_types"] = json!([kind.id()]);
            }
            Listing::whole(parse_search(&client.call("music/search", args).await?))
        }
        Source::Inside(item) => match item.kind {
            MediaType::Artist => {
                let albums = client
                    .call("music/artists/artist_albums", of(item, sorted))
                    .await?;
                let mut listing = Listing::page(&albums, offset, limit);
                if offset == 0 && query.filter.is_empty() {
                    let links = [
                        link(tr!("Top tracks"), Source::TopTracks(item.clone())),
                        link(tr!("All tracks"), Source::ArtistTracks(item.clone())),
                        link(tr!("Similar artists"), Source::SimilarArtists(item.clone())),
                    ];
                    listing.entries.splice(0..0, links);
                }
                listing
            }
            MediaType::Album => Listing::page(
                &client
                    .call("music/albums/album_tracks", of(item, sorted))
                    .await?,
                offset,
                limit,
            ),
            MediaType::Playlist => Listing::page(
                &client
                    .call("music/playlists/playlist_tracks", of(item, sorted))
                    .await?,
                offset,
                limit,
            ),
            MediaType::Podcast => Listing::page(
                &client
                    .call("music/podcasts/podcast_episodes", of(item, sorted))
                    .await?,
                offset,
                limit,
            ),
            MediaType::Genre => Listing::whole(parse_rows(
                &client
                    .call("music/genres/overview", of(item, json!({})))
                    .await?,
                false,
            )),
            _ => Listing::default(),
        },
        Source::ArtistTracks(item) => Listing::page(
            &client
                .call("music/artists/artist_tracks", of(item, sorted))
                .await?,
            offset,
            limit,
        ),
        Source::TopTracks(item) => Listing::whole(items(
            &client
                .call("music/artists/top_tracks", of(item, json!({})))
                .await?,
        )),
        Source::SimilarArtists(item) => Listing::whole(items(
            &client
                .call("music/artists/similar_artists", of(item, json!({})))
                .await?,
        )),
        Source::SimilarTracks(item) => Listing::whole(items(
            &client
                .call("music/tracks/similar_tracks", of(item, json!({})))
                .await?,
        )),
        Source::Given(given) => Listing::whole(given.iter().cloned().map(Entry::Item).collect()),
    })
}

/// Rows of recommendations. Servers may send a row's items with it or, when
/// `readable`, leave them to be asked for.
fn parse_rows(value: &Value, readable: bool) -> Vec<Entry> {
    let rows = value.as_array().into_iter().flatten();
    rows.filter_map(|row| {
        let folder = Item::parse(row)?;
        let given = row.get("items").map(Item::parse_list).unwrap_or_default();
        let source = if !given.is_empty() {
            Source::Given(given)
        } else if readable {
            Source::Row {
                provider: folder.provider.clone(),
                item_id: folder.item_id.clone(),
            }
        } else {
            return None;
        };
        let title = match row
            .get("subtitle")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        {
            Some(subtitle) => format!("{}, {subtitle}", folder.name),
            None => folder.name,
        };
        Some(Entry::Link { title, source })
    })
    .collect()
}

/// Search results in one list, the likeliest kinds first.
fn parse_search(value: &Value) -> Vec<Entry> {
    [
        "artists",
        "albums",
        "tracks",
        "playlists",
        "radio",
        "podcasts",
        "audiobooks",
        "genres",
    ]
    .iter()
    .filter_map(|group| value.get(group))
    .flat_map(items)
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_page_may_have_more_after_it() {
        let full: Vec<Value> = (0..PAGE)
            .map(|i| json!({ "name": format!("n{i}") }))
            .collect();
        assert_eq!(
            Listing::page(&json!(full), 400, PAGE).next,
            Some(400 + PAGE)
        );
        let short = Listing::page(&json!([{"name": ".."}, {"name": "a"}]), 0, PAGE);
        assert_eq!((short.entries.len(), short.next), (1, None));
    }

    #[test]
    fn rows_open_their_items_wherever_those_are() {
        let rows = json!([
            {"name": "Mixes", "item_id": "mix", "provider": "spotify", "items": []},
            {"name": "Recent", "item_id": "r", "provider": "library", "subtitle": "Yours",
             "items": [{"name": "Song", "media_type": "track"}]},
        ]);
        let entries = parse_rows(&rows, true);
        assert!(
            matches!(&entries[0], Entry::Link { source: Source::Row { item_id, .. }, .. } if item_id == "mix")
        );
        assert!(
            matches!(&entries[1], Entry::Link { title, source: Source::Given(i) } if title == "Recent, Yours" && i.len() == 1)
        );
        assert_eq!(parse_rows(&rows, false).len(), 1);
    }

    #[test]
    fn a_full_shelf_ends_with_the_way_to_the_rest() {
        let some = |n: usize| -> Vec<Entry> {
            let all: Vec<_> = (0..n).map(|i| json!({ "name": format!("n{i}") })).collect();
            items(&json!(all))
        };
        let shelf = |n| shelf("Mixes".into(), some(n), Source::RecentlyPlayed);
        assert_eq!(shelf(0), None);
        assert_eq!(shelf(3).unwrap().entries.len(), 3);
        let full = shelf(SHELF + 5).unwrap().entries;
        assert_eq!(full.len(), SHELF + 1);
        assert!(matches!(&full[SHELF], Entry::Link { title, .. } if title == "Mixes"));
    }

    #[test]
    fn a_track_without_a_picture_has_its_albums() {
        let cover = json!({ "images": [{ "type": "fanart", "proxy_id": "f" }, { "type": "thumb", "proxy_id": "c" }] });
        let album = json!({ "name": "A", "metadata": cover });
        let of = |v: Value| Item::parse(&v).unwrap().image;
        assert_eq!(of(album.clone()).as_deref(), Some("c"));
        assert_eq!(
            of(json!({ "name": "T", "album": album })).as_deref(),
            Some("c")
        );
        assert_eq!(
            of(json!({ "name": "T", "image": { "proxy_id": "i" } })).as_deref(),
            Some("i")
        );
        assert_eq!(of(json!({ "name": "T" })), None);
    }

    #[test]
    fn search_groups_become_one_list() {
        let found = json!({"tracks": [{"name": "T", "media_type": "track"}], "artists": [{"name": "A", "media_type": "artist"}], "radio": null});
        let labels: Vec<_> = parse_search(&found)
            .iter()
            .map(|e| e.label(&Rows::default(), true))
            .collect();
        assert_eq!(labels, ["A, artist", "T, track"]);
    }
}
