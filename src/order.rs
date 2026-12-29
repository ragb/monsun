//! The orders a list of music can be put in. The server does the sorting, as lists come in pages.

use serde_json::Value;

use crate::library::Source;
use crate::model::MediaType;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// The order an album or playlist has itself.
    Own,
    Name,
    NameDown,
    Artist,
    Album,
    Newest,
    Oldest,
    Added,
    Liked,
    Played,
    MostPlayed,
    Shortest,
    Longest,
}

impl Order {
    const ALL: [Self; 13] = [
        Self::Own,
        Self::Name,
        Self::NameDown,
        Self::Artist,
        Self::Album,
        Self::Newest,
        Self::Oldest,
        Self::Added,
        Self::Liked,
        Self::Played,
        Self::MostPlayed,
        Self::Shortest,
        Self::Longest,
    ];

    /// Its name in the settings.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Own => "own",
            Self::Name => "name",
            Self::NameDown => "name_down",
            Self::Artist => "artist",
            Self::Album => "album",
            Self::Newest => "newest",
            Self::Oldest => "oldest",
            Self::Added => "added",
            Self::Liked => "liked",
            Self::Played => "played",
            Self::MostPlayed => "most_played",
            Self::Shortest => "shortest",
            Self::Longest => "longest",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|o| o.id() == id)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Own => tr!("Original order"),
            Self::Name => tr!("Name"),
            Self::NameDown => tr!("Name, Z to A"),
            Self::Artist => tr!("Artist"),
            Self::Album => tr!("Album"),
            Self::Newest => tr!("Newest first"),
            Self::Oldest => tr!("Oldest first"),
            Self::Added => tr!("Recently added first"),
            Self::Liked => tr!("Recently made favorite first"),
            Self::Played => tr!("Recently played first"),
            Self::MostPlayed => tr!("Most played first"),
            Self::Shortest => tr!("Shortest first"),
            Self::Longest => tr!("Longest first"),
        }
    }

    /// The end of "Albums: 20 items, …".
    pub fn sorted(self) -> &'static str {
        match self {
            Self::Own => tr!("in their original order"),
            Self::Name => tr!("by name"),
            Self::NameDown => tr!("by name, Z to A"),
            Self::Artist => tr!("by artist"),
            Self::Album => tr!("by album"),
            Self::Newest => tr!("newest first"),
            Self::Oldest => tr!("oldest first"),
            Self::Added => tr!("recently added first"),
            Self::Liked => tr!("recently made favorite first"),
            Self::Played => tr!("recently played first"),
            Self::MostPlayed => tr!("most played first"),
            Self::Shortest => tr!("shortest first"),
            Self::Longest => tr!("longest first"),
        }
    }

    /// What the server sorts `source` by for it, and which way.
    fn sort(self, source: &Source) -> (&'static str, &'static str) {
        let inside = |kind| matches!(source, Source::Inside(item) if item.kind == kind);
        let date = if inside(MediaType::Podcast) {
            "position"
        } else if inside(MediaType::Artist) {
            "release_date"
        } else {
            "year"
        };
        // Without "The" and the like in front, where the server can.
        let name = if inside(MediaType::Playlist) {
            "name"
        } else {
            "sort_name"
        };
        match self {
            Self::Own if inside(MediaType::Album) => ("track_number", "asc"),
            Self::Own => ("position", "asc"),
            Self::Name => (name, "asc"),
            Self::NameDown => (name, "desc"),
            Self::Artist => ("artist_name", "asc"),
            Self::Album => ("album_name", "asc"),
            Self::Newest => (date, "desc"),
            Self::Oldest => (date, "asc"),
            Self::Added => ("timestamp_added", "desc"),
            Self::Liked => ("favorite_timestamp", "desc"),
            Self::Played => ("last_played", "desc"),
            Self::MostPlayed => ("play_count", "desc"),
            Self::Shortest => ("duration", "asc"),
            Self::Longest => ("duration", "desc"),
        }
    }

    /// Asks for this order in the arguments of a command that lists or plays `source`.
    /// Nothing to ask for the one lists come in anyway.
    pub fn ask(self, source: &Source, args: &mut Value) {
        if source.orders().first().is_some_and(|usual| *usual != self) {
            let (field, direction) = self.sort(source);
            args["sort_field"] = field.into();
            args["sort_direction"] = direction.into();
        }
    }
}

impl Source {
    /// The orders that make sense for it, the usual one first. None if it has only its own.
    pub fn orders(&self) -> &'static [Order] {
        use Order::*;
        match self {
            Self::Library { kind, favorites } => match (kind, favorites) {
                (MediaType::Album, false) => &[
                    Name, NameDown, Artist, Newest, Oldest, Added, Played, MostPlayed,
                ],
                (MediaType::Album, true) => &[
                    Name, NameDown, Artist, Newest, Oldest, Liked, Added, Played, MostPlayed,
                ],
                (MediaType::Track, false) => &[
                    Name, NameDown, Artist, Added, Played, MostPlayed, Shortest, Longest,
                ],
                (MediaType::Track, true) => &[
                    Name, NameDown, Artist, Liked, Added, Played, MostPlayed, Shortest, Longest,
                ],
                (MediaType::Audiobook, false) => {
                    &[Name, NameDown, Added, Played, Shortest, Longest]
                }
                (MediaType::Audiobook, true) => {
                    &[Name, NameDown, Liked, Added, Played, Shortest, Longest]
                }
                (
                    MediaType::Artist | MediaType::Playlist | MediaType::Radio | MediaType::Podcast,
                    false,
                ) => &[Name, NameDown, Added, Played, MostPlayed],
                (
                    MediaType::Artist | MediaType::Playlist | MediaType::Radio | MediaType::Podcast,
                    true,
                ) => &[Name, NameDown, Liked, Added, Played, MostPlayed],
                _ => &[],
            },
            Self::Inside(item) => match item.kind {
                MediaType::Artist => &[Name, NameDown, Newest, Oldest],
                MediaType::Album => &[Own, Name, Artist, Shortest, Longest],
                MediaType::Playlist => &[Own, Name, Artist, Album, Added, Shortest, Longest],
                MediaType::Podcast => &[Newest, Oldest, Shortest, Longest],
                _ => &[],
            },
            Self::ArtistTracks(_) => &[Name, NameDown, Album, Shortest, Longest],
            _ => &[],
        }
    }

    /// What its order is remembered under. An album or playlist has an order of its own that
    /// matters, so another one is for that visit only.
    pub fn order_key(&self) -> Option<String> {
        match self {
            Self::Library {
                kind,
                favorites: false,
            } => Some(format!("library_{}", kind.id())),
            Self::Library {
                kind,
                favorites: true,
            } => Some(format!("favorite_{}", kind.id())),
            Self::Inside(item) if item.kind == MediaType::Artist => Some("artist_albums".into()),
            Self::Inside(item) if item.kind == MediaType::Podcast => {
                Some("podcast_episodes".into())
            }
            Self::ArtistTracks(_) => Some("artist_tracks".into()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::model::Item;

    fn inside(kind: &str) -> Source {
        Source::Inside(Box::new(
            Item::parse(&json!({ "name": "x", "media_type": kind })).unwrap(),
        ))
    }

    #[test]
    fn every_order_has_a_name_that_leads_back_to_it() {
        for order in Order::ALL {
            assert_eq!(Order::from_id(order.id()), Some(order));
        }
        assert_eq!(Order::from_id("from the future"), None);
    }

    #[test]
    fn the_usual_order_is_not_asked_for() {
        let albums = Source::Library {
            kind: MediaType::Album,
            favorites: false,
        };
        let mut args = json!({});
        Order::Name.ask(&albums, &mut args);
        assert_eq!(args, json!({}));
        Order::Newest.ask(&albums, &mut args);
        assert_eq!(
            args,
            json!({ "sort_field": "year", "sort_direction": "desc" })
        );
    }

    #[test]
    fn newest_is_what_each_list_knows_of_age() {
        let field = |kind| Order::Oldest.sort(&inside(kind)).0;
        assert_eq!(
            (field("podcast"), field("artist")),
            ("position", "release_date")
        );
    }

    #[test]
    fn only_lists_with_an_order_to_choose_have_any() {
        assert!(
            Source::Search {
                text: "x".into(),
                kind: None
            }
            .orders()
            .is_empty()
        );
        assert!(Source::Discover.orders().is_empty() && Source::RecentlyPlayed.orders().is_empty());
        assert_eq!(inside("playlist").orders()[0], Order::Own);
        assert_eq!(inside("playlist").order_key(), None);
    }
}
