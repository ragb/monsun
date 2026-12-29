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
            Self::Inside(item) => item.kind != MediaType::Genre,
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

/// A row of the start screen.
#[derive(Debug, Clone, PartialEq)]
pub struct HomeRow {
    pub entry: Entry,
    /// The recommendations it's one of.
    pub from: Option<String>,
}

impl From<Entry> for HomeRow {
    fn from(entry: Entry) -> Self {
        Self { entry, from: None }
    }
}

/// The ways into the library, on the start screen.
pub fn home() -> Vec<HomeRow> {
    let library = |title, kind| {
        link(
            title,
            Source::Library {
                kind,
                favorites: false,
            },
        )
    };
    let ways = [
        library(tr!("Artists"), MediaType::Artist),
        library(tr!("Albums"), MediaType::Album),
        library(tr!("Tracks"), MediaType::Track),
        library(tr!("Playlists"), MediaType::Playlist),
        library(tr!("Radio stations"), MediaType::Radio),
        library(tr!("Podcasts"), MediaType::Podcast),
        library(tr!("Audiobooks"), MediaType::Audiobook),
        library(tr!("Genres"), MediaType::Genre),
        link(tr!("Favorites"), Source::Favorites),
        link(tr!("Browse music providers"), Source::Browse(None)),
    ];
    ways.map(HomeRow::from).into()
}

/// How many rows the start screen's lists have, but for the way to the rest.
const HOME_ROWS: usize = 10;
/// How many of them can be unfinished podcasts and audiobooks.
const HOME_UNFINISHED: usize = 4;
/// How many each group of recommendations gives.
const HOME_EACH: usize = 2;
/// The groups the start screen shows elsewhere.
const HOME_ELSEWHERE: [&str; 2] = ["in_progress", "recently_played"];

/// What the user can go on listening to: the unfinished first, then what was played last.
pub async fn going_on(client: &Client) -> Result<Vec<HomeRow>, ApiError> {
    let (unfinished, played) = futures_util::try_join!(
        client.call("music/in_progress_items", json!({ "limit": HOME_ROWS })),
        client.call(
            "music/recently_played_items",
            json!({ "limit": HOME_ROWS + HOME_UNFINISHED })
        ),
    )?;
    Ok(go_on_with(
        Item::parse_list(&unfinished),
        Item::parse_list(&played),
    ))
}

fn go_on_with(unfinished: Vec<Item>, played: Vec<Item>) -> Vec<HomeRow> {
    let (some_unfinished, some_played) = (!unfinished.is_empty(), !played.is_empty());
    let mut items: Vec<Item> = unfinished.into_iter().take(HOME_UNFINISHED).collect();
    for item in played {
        if items.len() < HOME_ROWS && items.iter().all(|i| i.uri != item.uri) {
            items.push(item);
        }
    }
    let mut rows: Vec<HomeRow> = items.into_iter().map(|i| Entry::Item(i).into()).collect();
    rows.extend(
        some_played.then(|| link(tr!("All recently played"), Source::RecentlyPlayed).into()),
    );
    rows.extend(some_unfinished.then(|| link(tr!("All in progress"), Source::InProgress).into()));
    rows
}

/// The way to every group, there even when none could be read.
pub fn all_recommendations() -> HomeRow {
    link(tr!("All recommendations"), Source::Discover).into()
}

/// A few of each group of recommendations, those the server puts forward first.
pub async fn discover(client: &Client) -> Result<Vec<HomeRow>, ApiError> {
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
    // Some may be empty, so more than will fit.
    let read = groups.take(HOME_ROWS).map(|(title, source)| async move {
        let listing = list(client, &source, &Query::sorted(Order::Own), 0, HOME_EACH).await;
        // One that can't be read leaves the others.
        (title, listing.unwrap_or_default())
    });
    let mut rows: Vec<HomeRow> = Vec::new();
    for (title, listing) in futures_util::future::join_all(read).await {
        let new: Vec<_> = listing
            .entries
            .into_iter()
            .filter(|e| rows.iter().all(|r| r.entry != *e))
            .take(HOME_EACH)
            .collect();
        rows.extend(new.into_iter().map(|entry| HomeRow {
            entry,
            from: Some(title.clone()),
        }));
        if rows.len() >= HOME_ROWS {
            break;
        }
    }
    rows.push(all_recommendations());
    Ok(rows)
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
    fn the_unfinished_come_before_what_was_played() {
        let named = |prefix: &str, n: usize| -> Vec<Item> {
            let items: Vec<_> = (0..n)
                .map(|i| json!({ "name": format!("{prefix}{i}"), "uri": format!("{prefix}{i}") }))
                .collect();
            Item::parse_list(&json!(items))
        };
        let titles = |rows: Vec<HomeRow>| {
            rows.iter()
                .map(|r| r.entry.label(&Rows::default(), false))
                .collect::<Vec<_>>()
        };
        assert!(go_on_with(Vec::new(), Vec::new()).is_empty());
        let rows = titles(go_on_with(named("u", 6), named("p", 14)));
        assert_eq!(rows.len(), HOME_ROWS + 2);
        assert_eq!(
            (&*rows[3], &*rows[4], &*rows[10], &*rows[11]),
            ("u3", "p0", "All recently played", "All in progress")
        );
        assert_eq!(
            titles(go_on_with(named("a", 1), named("a", 2))),
            ["a0", "a1", "All recently played", "All in progress"],
            "no item twice"
        );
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
