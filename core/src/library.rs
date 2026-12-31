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

    /// The artist, album, playlist or podcast it's about, which has a page.
    pub fn about(&self) -> Option<&Item> {
        match self {
            Self::Inside(item) => (!matches!(item.kind, MediaType::Genre)).then_some(item),
            Self::ArtistTracks(item) | Self::TopTracks(item) | Self::SimilarArtists(item) => {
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
    /// The entries in groups instead, for what has several kinds of them.
    pub shelves: Option<Vec<Shelf>>,
}

impl Listing {
    pub fn whole(entries: Vec<Entry>) -> Self {
        Self {
            entries,
            ..Self::default()
        }
    }

    fn shelves(shelves: impl IntoIterator<Item = Option<Shelf>>) -> Self {
        Self {
            shelves: Some(shelves.into_iter().flatten().collect()),
            ..Self::default()
        }
    }

    /// How many items it has.
    pub fn count(&self) -> usize {
        let shelves = self.shelves.iter().flatten();
        let items = |s: &Shelf| s.entries.iter().filter(|e| e.item().is_some()).count();
        self.entries.len() + shelves.map(items).sum::<usize>()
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
            shelves: None,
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

/// The groups of recommendations, those the server puts forward first. All of them, or only as
/// many as the start screen has, which has some of its own.
pub async fn discover(client: &Client, all: bool) -> Result<Vec<Shelf>, ApiError> {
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
            Entry::Link { title, source } if all || !elsewhere(&source) => Some((title, source)),
            _ => None,
        });
    let most = if all { usize::MAX } else { SHELVES };
    let read = groups.take(most).map(|(title, source)| async move {
        let query = Query::sorted(Order::Own);
        let listing = Box::pin(list(client, &source, &query, 0, SHELF)).await;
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

/// An item with all the server knows of it. What names it elsewhere may have only the name.
pub async fn whole(client: &Client, item: &Item) -> Result<Item, ApiError> {
    let Some(name) = collection(item.kind) else {
        return Ok(item.clone());
    };
    let args = json!({ "item_id": item.item_id, "provider_instance_id_or_domain": item.provider });
    let answer = client.call(&format!("music/{name}/get"), args).await?;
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
        Source::Discover => Listing {
            shelves: Some(discover(client, true).await?),
            ..Listing::default()
        },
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
        Source::Favorites => {
            let read = FAVORITE_KINDS.iter().map(|(kind, title)| async move {
                let source = Source::Library {
                    kind: *kind,
                    favorites: true,
                };
                let orders = source.orders();
                let liked = orders.iter().find(|order| **order == Order::Liked);
                let query = Query::sorted(*liked.unwrap_or(&orders[0]));
                let listing = Box::pin(list(client, &source, &query, 0, SHELF)).await?;
                Ok::<_, ApiError>(shelf(title.text().into(), listing.entries, source))
            });
            Listing::shelves(futures_util::future::try_join_all(read).await?)
        }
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
            found(&client.call("music/search", args).await?, text, *kind)
        }
        Source::Inside(item) => match item.kind {
            MediaType::Artist => {
                let albums = client
                    .call("music/artists/artist_albums", of(item, sorted))
                    .await?;
                Listing::page(&albums, offset, limit)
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
            MediaType::Genre => {
                let args = of(item, json!({}));
                let rows = client.call("music/genres/overview", args).await?;
                let rows = parse_rows(&rows, false).into_iter();
                Listing::shelves(rows.map(|row| match row {
                    Entry::Link { title, source } => match &source {
                        Source::Given(items) => {
                            let entries = items.iter().cloned().map(Entry::Item).collect();
                            shelf(title, entries, source)
                        }
                        _ => None,
                    },
                    Entry::Item(_) => None,
                }))
            }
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

/// What the server calls each kind of thing it found, the likeliest first.
const SEARCH_GROUPS: [(&str, MediaType, Marked); 8] = [
    ("artists", MediaType::Artist, mark!("Artists")),
    ("albums", MediaType::Album, mark!("Albums")),
    ("tracks", MediaType::Track, mark!("Tracks")),
    ("playlists", MediaType::Playlist, mark!("Playlists")),
    ("radio", MediaType::Radio, mark!("Radio stations")),
    ("podcasts", MediaType::Podcast, mark!("Podcasts")),
    ("audiobooks", MediaType::Audiobook, mark!("Audiobooks")),
    ("genres", MediaType::Genre, mark!("Genres")),
];

/// Everything a search for `text` found, the likeliest kinds first, as one list. Unlike the
/// groups `list` gives, none is cut to a shelf: for choosing among all of them.
pub async fn search_items(client: &Client, text: &str) -> Result<Vec<Item>, ApiError> {
    let args = json!({ "search_query": text, "limit": 25 });
    Ok(found_items(&client.call("music/search", args).await?))
}

fn found_items(value: &Value) -> Vec<Item> {
    SEARCH_GROUPS
        .iter()
        .filter_map(|(group, ..)| value.get(group))
        .flat_map(Item::parse_list)
        .collect()
}

/// What a search found: groups, or the one group asked for.
fn found(value: &Value, text: &str, kind: Option<MediaType>) -> Listing {
    let groups = SEARCH_GROUPS.iter().map(|(group, kind, title)| {
        let items = value.get(group).map(items).unwrap_or_default();
        (items, *kind, title)
    });
    if kind.is_some() {
        return Listing::whole(groups.flat_map(|(items, ..)| items).collect());
    }
    Listing::shelves(groups.map(|(items, kind, title)| {
        let (text, kind) = (text.to_owned(), Some(kind));
        shelf(title.text().into(), items, Source::Search { text, kind })
    }))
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
    fn a_search_gives_groups_unless_one_was_asked_for() {
        let answer = json!({"tracks": [{"name": "T", "media_type": "track"}], "artists": [{"name": "A", "media_type": "artist"}], "radio": null});
        let all = found(&answer, "x", None);
        assert_eq!((all.count(), all.entries.len()), (2, 0));
        let titles: Vec<_> = all.shelves.iter().flatten().map(|s| &s.title).collect();
        assert_eq!(titles, ["Artists", "Tracks"]);
        let tracks = json!({"tracks": [{"name": "T", "media_type": "track"}]});
        let tracks = found(&tracks, "x", Some(MediaType::Track));
        assert_eq!((tracks.entries.len(), tracks.shelves), (1, None));
    }

    #[test]
    fn every_item_a_search_found_is_there_as_one_list() {
        let tracks: Vec<Value> = (0..20)
            .map(|i| json!({ "name": format!("t{i}"), "media_type": "track" }))
            .collect();
        let answer = json!({"tracks": tracks, "artists": [{"name": "A", "media_type": "artist"}]});
        let all = found_items(&answer);
        // More than a shelf holds, with the artists first, as in the groups.
        assert_eq!(all.len(), 21);
        assert_eq!(all[0].kind, MediaType::Artist);
        // The groups cut them, which is why voice search can't use those.
        assert!(found(&answer, "x", None).count() < 21);
    }
}
