//! What the rows of music say: the name first, then the details the user wants.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::model::{Item, MediaType, QueueItem, duration};

/// Which details rows have, in the order they're said.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[allow(clippy::struct_excessive_bools)]
pub struct Details {
    pub artist: bool,
    /// Only in lists that mix them.
    pub kind: bool,
    pub album: bool,
    pub number: bool,
    pub year: bool,
    pub length: bool,
    pub source: bool,
    pub quality: bool,
    pub progress: bool,
    pub favorite: bool,
    pub library: bool,
}

impl Default for Details {
    fn default() -> Self {
        Self {
            artist: true,
            kind: true,
            album: true,
            number: false,
            year: true,
            length: true,
            source: false,
            quality: false,
            progress: true,
            favorite: true,
            library: false,
        }
    }
}

impl Details {
    /// Each detail with what the preferences call it.
    pub fn choices(&mut self) -> [(&'static str, &mut bool); 11] {
        [
            ("&Artist", &mut self.artist),
            ("&Kind, such as album or track, in lists that mix them", &mut self.kind),
            ("Al&bum", &mut self.album),
            ("Track &number", &mut self.number),
            ("&Year", &mut self.year),
            ("&Length", &mut self.length),
            ("&Source, such as Spotify or local files", &mut self.source),
            ("Sound &quality", &mut self.quality),
            ("How much was &played, of podcasts and audiobooks", &mut self.progress),
            ("Whether it's a &favorite", &mut self.favorite),
            ("Whether it's in the l&ibrary", &mut self.library),
        ]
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
            let Some(name) = text(provider, "name") else { continue };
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
        let own = std::iter::once(&item.provider).filter(|_| item.sources.is_empty() && !from_library);
        for id in item.sources.iter().chain(own).filter(|id| !id.is_empty()) {
            let name = self.sources.get(id).map_or(id.as_str(), String::as_str);
            if !names.contains(&name) {
                names.push(name);
            }
        }
        (!names.is_empty()).then(|| names.join(" and "))
    }

    /// The item as a line in a list: what tells rows apart first, details after.
    /// `mixed` lists say what each row is.
    pub fn item(&self, item: &Item, mixed: bool) -> String {
        let show = &self.details;
        let mut parts = vec![item.title()];
        let mut add = |wanted: bool, part: Option<String>| parts.extend(part.filter(|_| wanted));
        let track = item.kind == MediaType::Track;
        add(show.artist, Some(item.artist_names()).filter(|a| !a.is_empty()));
        add(show.kind && mixed && item.kind != MediaType::Folder, Some(item.kind.word().to_owned()));
        add(show.album && track, item.album.as_ref().map(|a| a.name.clone()));
        add(show.number && track, item.number());
        add(show.year, item.year.map(|y| y.to_string()));
        add(show.length, item.seconds.map(duration));
        add(show.source && item.kind != MediaType::Folder, self.source(item));
        add(show.quality && track, item.quality.clone());
        let progress = || {
            if item.fully_played {
                Some("played".to_owned())
            } else {
                item.resume_seconds.map(|at| format!("played up to {}", duration(at)))
            }
        };
        add(show.progress, progress());
        add(show.favorite && item.favorite, Some("favorite".into()));
        add(show.library && item.in_library(), Some("in the library".into()));
        // Always: it won't play.
        add(!item.available, Some("unavailable".into()));
        parts.join(", ")
    }

    pub fn queue_item(&self, item: &QueueItem) -> String {
        let mut label = match &item.media {
            Some(media) => self.item(media, false),
            None => match item.seconds.filter(|_| self.details.length) {
                Some(seconds) => format!("{}, {}", item.name, duration(seconds)),
                None => item.name.clone(),
            },
        };
        if !item.available {
            label.push_str(", unavailable");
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
        assert_eq!(rows.item(&track(), false), "So What (Live), Miles Davis, Kind of Blue, 9 min 5 sec, favorite");
        assert_eq!(rows.item(&track(), true), "So What (Live), Miles Davis, track, Kind of Blue, 9 min 5 sec, favorite");
    }

    #[test]
    fn rows_say_what_the_user_wants() {
        let mut rows = Rows::default();
        rows.read_sources(&json!([
            {"instance_id": "spotify--a", "domain": "spotify", "name": "Spotify"},
            {"instance_id": "files--b", "domain": "filesystem_local", "name": "Local files"},
        ]));
        for (_, wanted) in rows.details.choices() {
            *wanted = !*wanted;
        }
        assert_eq!(
            rows.item(&track(), true),
            "So What (Live), disc 2 track 1, Spotify and Local files, FLAC 96 kHz 24 bit, in the library"
        );
    }

    #[test]
    fn an_item_outside_the_library_names_its_provider() {
        let mut rows = Rows { details: Details { source: true, ..Details::default() }, ..Rows::default() };
        let item = Item::parse(&json!({"name": "X", "media_type": "album", "provider": "qobuz"})).unwrap();
        assert_eq!(rows.item(&item, false), "X, qobuz", "the ID, while the name isn't known");
        rows.read_sources(&json!([{"instance_id": "qobuz--1", "domain": "qobuz", "name": "Qobuz"}]));
        assert_eq!(rows.item(&item, false), "X, Qobuz");
    }
}
