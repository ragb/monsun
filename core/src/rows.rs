//! What the rows of music say: the name first, then the details the user wants, in their order.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::model::{Item, MediaType, QueueItem, duration};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Detail {
    Artist,
    /// Only in lists that mix them.
    Kind,
    Album,
    Number,
    Year,
    Length,
    Source,
    Quality,
    Progress,
    Favorite,
    Library,
}

impl Detail {
    /// What the preferences call it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Artist => tr!("Artist"),
            Self::Kind => tr!("Kind, where they are mixed"),
            Self::Album => tr!("Album"),
            Self::Number => tr!("Track number"),
            Self::Year => tr!("Year"),
            Self::Length => tr!("Length"),
            Self::Source => tr!("Source"),
            Self::Quality => tr!("Sound quality"),
            Self::Progress => tr!("How much was played"),
            Self::Favorite => tr!("Favorite"),
            Self::Library => tr!("In the library"),
        }
    }

    /// What it's called over a column.
    pub fn heading(self) -> &'static str {
        match self {
            Self::Kind => tr!("Kind"),
            Self::Number => tr!("Number"),
            Self::Progress => tr!("Played"),
            other => other.name(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Choice {
    pub detail: Detail,
    pub shown: bool,
}

/// Every detail, in the order rows say them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Value")]
pub struct Details(pub Vec<Choice>);

impl Default for Details {
    fn default() -> Self {
        use Detail::{
            Album, Artist, Favorite, Kind, Length, Library, Number, Progress, Quality, Source, Year,
        };
        let all = [
            Artist, Kind, Album, Number, Year, Length, Source, Quality, Progress, Favorite, Library,
        ];
        let shown = |detail| !matches!(detail, Number | Source | Quality | Library);
        Self(
            all.map(|detail| Choice {
                detail,
                shown: shown(detail),
            })
            .into(),
        )
    }
}

impl From<Value> for Details {
    /// Reads what it can: settings from another version must not fail as a whole. The first
    /// version had no order, just `{"artist": true}`.
    fn from(saved: Value) -> Self {
        let read = |detail: &Value, shown: &Value| {
            Some(Choice {
                detail: Detail::deserialize(detail).ok()?,
                shown: shown.as_bool()?,
            })
        };
        let default = Self::default().0;
        let mut choices: Vec<Choice> = match &saved {
            Value::Array(list) => list
                .iter()
                .filter_map(|c| read(c.get("detail")?, c.get("shown")?))
                .collect(),
            Value::Object(map) => {
                let known: Vec<Choice> = map
                    .iter()
                    .filter_map(|(name, on)| read(&name.as_str().into(), on))
                    .collect();
                default
                    .iter()
                    .filter_map(|d| known.iter().find(|c| c.detail == d.detail).copied())
                    .collect()
            }
            _ => Vec::new(),
        };
        let mut once = Vec::new();
        choices.retain(|c| {
            !once.contains(&c.detail) && {
                once.push(c.detail);
                true
            }
        });
        // Those it doesn't have come last.
        choices.extend(default.into_iter().filter(|d| !once.contains(&d.detail)));
        Self(choices)
    }
}

impl Details {
    fn shows(&self, detail: Detail) -> bool {
        self.0.iter().any(|c| c.detail == detail && c.shown)
    }
}

/// How rows are worded.
#[derive(Debug, Clone, Default)]
pub struct Rows {
    pub details: Details,
    /// The names of the music providers, by their IDs.
    pub sources: HashMap<String, String>,
}

impl Rows {
    /// Takes the names from the server's list of providers.
    pub fn read_sources(&mut self, providers: &Value) {
        let text = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).map(str::to_owned);
        self.sources.clear();
        for provider in providers.as_array().into_iter().flatten() {
            let Some(name) = text(provider, "name") else {
                continue;
            };
            // The domain stands for the first of several accounts there.
            if let Some(domain) = text(provider, "domain") {
                self.sources.entry(domain).or_insert_with(|| name.clone());
            }
            if let Some(id) = text(provider, "instance_id") {
                self.sources.insert(id, name);
            }
        }
    }

    fn source(&self, item: &Item) -> Option<String> {
        let mut names: Vec<&str> = Vec::new();
        let from_library = item.sources.is_empty() && item.in_library();
        let own =
            std::iter::once(&item.provider).filter(|_| item.sources.is_empty() && !from_library);
        for id in item.sources.iter().chain(own).filter(|id| !id.is_empty()) {
            let name = self.sources.get(id).map_or(id.as_str(), String::as_str);
            if !names.contains(&name) {
                names.push(name);
            }
        }
        (!names.is_empty()).then(|| names.join(tr!(" and ")))
    }

    /// The item as a line in a list: what tells rows apart first, details after.
    /// `mixed` lists say what each row is.
    pub fn item(&self, item: &Item, mixed: bool) -> String {
        let mut parts = vec![item.title()];
        let shown = self.details.0.iter().filter(|c| c.shown);
        parts.extend(shown.filter_map(|c| self.detail(c.detail, item, mixed)));
        // Always: it won't play.
        if !item.available {
            parts.push(tr!("unavailable").into());
        }
        parts.join(", ")
    }

    /// What `detail` is for `item`, if it has it.
    fn detail(&self, detail: Detail, item: &Item, mixed: bool) -> Option<String> {
        let track = item.kind == MediaType::Track;
        let folder = item.kind == MediaType::Folder;
        match detail {
            Detail::Artist => Some(item.artist_names()).filter(|a| !a.is_empty()),
            Detail::Kind => (mixed && !folder).then(|| item.kind.word().to_owned()),
            Detail::Album => item
                .album
                .as_ref()
                .filter(|_| track)
                .map(|a| a.name.clone()),
            Detail::Number => item.number().filter(|_| track),
            Detail::Year => item.year.map(|y| y.to_string()),
            Detail::Length => item.seconds.map(duration),
            Detail::Source => self.source(item).filter(|_| !folder),
            Detail::Quality => item.quality.clone().filter(|_| track),
            Detail::Progress if item.fully_played => Some(tr!("played").into()),
            Detail::Progress => item
                .resume_seconds
                .map(|at| tr!("played up to {time}", time = duration(at))),
            Detail::Favorite => item.favorite.then(|| tr!("favorite").into()),
            Detail::Library => item.in_library().then(|| tr!("in the library").into()),
        }
    }

    /// The details `items` have, in the user's order: the columns of a table of them.
    pub fn columns<'a>(&self, items: impl Iterator<Item = &'a Item>, mixed: bool) -> Vec<Detail> {
        let shown = self.details.0.iter().filter(|c| c.shown);
        let mut missing: Vec<Detail> = shown.map(|c| c.detail).collect();
        let mut found = Vec::new();
        for item in items {
            missing.retain(|detail| {
                let has = self.detail(*detail, item, mixed).is_some();
                if has {
                    found.push(*detail);
                }
                !has
            });
            if missing.is_empty() {
                break;
            }
        }
        let shown = self.details.0.iter().map(|c| c.detail);
        shown.filter(|d| found.contains(d)).collect()
    }

    /// What `item` has in each of `columns`, after its name.
    pub fn cells(&self, item: &Item, columns: &[Detail], mixed: bool) -> Vec<String> {
        let mut title = item.title();
        if !item.available {
            title = format!("{title}, {}", tr!("unavailable"));
        }
        let detail = |detail: &Detail| {
            let text = self.detail(*detail, item, mixed);
            match detail {
                // The heading says of what.
                Detail::Number => text.and(item.track_number).map(|track| {
                    match item.disc_number.filter(|disc| *disc > 1) {
                        Some(disc) => format!("{disc}-{track}"),
                        None => track.to_string(),
                    }
                }),
                Detail::Favorite | Detail::Library => text.map(|_| tr!("yes").to_owned()),
                _ => text,
            }
            .unwrap_or_default()
        };
        std::iter::once(title)
            .chain(columns.iter().map(detail))
            .collect()
    }

    pub fn queue_cells(&self, item: &QueueItem, columns: &[Detail]) -> Vec<String> {
        let mut cells = match &item.media {
            Some(media) => self.cells(media, columns, false),
            None => {
                let length = |column: &Detail| match (column, item.seconds) {
                    (Detail::Length, Some(seconds)) => duration(seconds),
                    _ => String::new(),
                };
                std::iter::once(item.name.clone())
                    .chain(columns.iter().map(length))
                    .collect()
            }
        };
        let known = item.media.as_ref().is_some_and(|media| !media.available);
        if !item.available && !known {
            cells[0].push_str(&format!(", {}", tr!("unavailable")));
        }
        cells
    }

    pub fn queue_item(&self, item: &QueueItem) -> String {
        let mut label = match &item.media {
            Some(media) => self.item(media, false),
            None => match item.seconds.filter(|_| self.details.shows(Detail::Length)) {
                Some(seconds) => format!("{}, {}", item.name, duration(seconds)),
                None => item.name.clone(),
            },
        };
        if !item.available {
            label.push_str(&format!(", {}", tr!("unavailable")));
        }
        label
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn track() -> Item {
        Item::parse(&json!({
            "item_id": 12, "provider": "library", "name": "So What", "version": "Live", "media_type": "track",
            "uri": "library://track/12", "duration": 545, "favorite": true, "disc_number": 2, "track_number": 1,
            "artists": [{"name": "Miles Davis", "media_type": "artist", "item_id": "1"}],
            "album": {"name": "Kind of Blue", "media_type": "album"},
            "provider_mappings": [
                {"provider_instance": "spotify--a", "provider_domain": "spotify",
                 "audio_format": {"content_type": "ogg", "sample_rate": 44100, "bit_depth": 16, "bit_rate": 320}},
                {"provider_instance": "files--b", "provider_domain": "filesystem_local",
                 "audio_format": {"content_type": "flac", "sample_rate": 96000, "bit_depth": 24, "bit_rate": 0}},
            ],
        }))
        .unwrap()
    }

    #[test]
    fn a_track_reads_name_first() {
        let rows = Rows::default();
        assert_eq!(
            rows.item(&track(), false),
            "So What (Live), Miles Davis, Kind of Blue, 9 min 5 sec, favorite"
        );
        assert_eq!(
            rows.item(&track(), true),
            "So What (Live), Miles Davis, track, Kind of Blue, 9 min 5 sec, favorite"
        );
    }

    #[test]
    fn a_table_has_the_columns_its_tracks_need() {
        let rows = Rows::default();
        let columns = rows.columns([track()].iter(), false);
        assert_eq!(
            columns,
            [
                Detail::Artist,
                Detail::Album,
                Detail::Length,
                Detail::Favorite
            ]
        );
        assert_eq!(
            rows.cells(&track(), &columns, false),
            [
                "So What (Live)",
                "Miles Davis",
                "Kind of Blue",
                "9 min 5 sec",
                "yes"
            ]
        );
    }

    #[test]
    fn rows_say_what_the_user_wants() {
        let mut rows = Rows::default();
        rows.read_sources(&json!([
            {"instance_id": "spotify--a", "domain": "spotify", "name": "Spotify"},
            {"instance_id": "files--b", "domain": "filesystem_local", "name": "Local files"},
        ]));
        for choice in &mut rows.details.0 {
            choice.shown = !choice.shown;
        }
        assert_eq!(
            rows.item(&track(), true),
            "So What (Live), disc 2 track 1, Spotify and Local files, FLAC 96 kHz 24 bit, in the library"
        );
        rows.details.0.reverse();
        assert_eq!(
            rows.item(&track(), true),
            "So What (Live), in the library, FLAC 96 kHz 24 bit, Spotify and Local files, disc 2 track 1"
        );
    }

    #[test]
    fn saved_details_keep_their_order_and_survive_other_versions() {
        let mut details = Details::default();
        details.0.swap(0, 6);
        let saved = serde_json::to_value(&details).unwrap();
        assert_eq!(serde_json::from_value::<Details>(saved).unwrap(), details);

        // As the first version saved it, without an order.
        let old: Details =
            serde_json::from_value(json!({"source": true, "artist": false, "new": true})).unwrap();
        assert!(
            old.shows(Detail::Source) && !old.shows(Detail::Artist) && old.shows(Detail::Album)
        );
        assert_eq!(old.0.len(), Details::default().0.len());

        let odd: Details = serde_json::from_value(
            json!([{"detail": "mood", "shown": true}, {"detail": "year", "shown": false}, 3]),
        )
        .unwrap();
        assert_eq!(
            odd.0[0],
            Choice {
                detail: Detail::Year,
                shown: false
            }
        );
        assert_eq!(odd.0.len(), Details::default().0.len());
        assert_eq!(
            serde_json::from_value::<Details>(json!("?")).unwrap(),
            Details::default()
        );
    }

    #[test]
    fn an_item_outside_the_library_names_its_provider() {
        let mut rows = Rows {
            details: json!([{"detail": "source", "shown": true}]).into(),
            ..Rows::default()
        };
        let item =
            Item::parse(&json!({"name": "X", "media_type": "album", "provider": "qobuz"})).unwrap();
        assert_eq!(
            rows.item(&item, false),
            "X, qobuz",
            "the ID, while the name isn't known"
        );
        rows.read_sources(
            &json!([{"instance_id": "qobuz--1", "domain": "qobuz", "name": "Qobuz"}]),
        );
        assert_eq!(rows.item(&item, false), "X, Qobuz");
    }
}
