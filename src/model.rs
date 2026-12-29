//! What the server sends, as much of it as the app uses.
//!
//! Read field by field, so that a value missing, null or new in another server
//! version costs that value and not the whole list.

use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

fn text(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or_default().to_owned()
}

fn some_text(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned)
}

fn flag(v: &Value, key: &str) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn number(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(Value::as_f64)
}

fn level(v: &Value, key: &str) -> Option<u8> {
    number(v, key).map(|n| n.clamp(0.0, 100.0) as u8)
}

fn list(v: &Value, key: &str) -> Vec<String> {
    let items = v.get(key).and_then(Value::as_array);
    items.into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect()
}

fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64()
}

/// A length for screen readers and eyes: "3 min 45 sec". "3:45" reads as a time of day.
pub fn duration(seconds: f64) -> String {
    let total = if seconds.is_finite() { seconds.max(0.0).round() as u64 } else { 0 };
    let (h, m, s) = (total / 3600, total / 60 % 60, total % 60);
    let mut parts = Vec::new();
    if h > 0 {
        parts.push(format!("{h} hr"));
    }
    if m > 0 {
        parts.push(format!("{m} min"));
    }
    if s > 0 || parts.is_empty() {
        parts.push(format!("{s} sec"));
    }
    parts.join(" ")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MediaType {
    Artist,
    Album,
    Track,
    Playlist,
    Radio,
    Audiobook,
    Podcast,
    PodcastEpisode,
    Genre,
    Folder,
    SoundEffect,
    Other,
}

impl MediaType {
    fn parse(name: &str) -> Self {
        match name {
            "artist" => Self::Artist,
            "album" => Self::Album,
            "track" => Self::Track,
            "playlist" => Self::Playlist,
            "radio" => Self::Radio,
            "audiobook" => Self::Audiobook,
            "podcast" => Self::Podcast,
            "podcast_episode" => Self::PodcastEpisode,
            "genre" => Self::Genre,
            "folder" => Self::Folder,
            "sound_effect" => Self::SoundEffect,
            _ => Self::Other,
        }
    }

    /// The server's name for it.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Artist => "artist",
            Self::Album => "album",
            Self::Track => "track",
            Self::Playlist => "playlist",
            Self::Radio => "radio",
            Self::Audiobook => "audiobook",
            Self::Podcast => "podcast",
            Self::PodcastEpisode => "podcast_episode",
            Self::Genre => "genre",
            Self::Folder => "folder",
            Self::SoundEffect => "sound_effect",
            Self::Other => "unknown",
        }
    }

    /// What a user calls it, after a name in a list of mixed things.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Radio => "radio station",
            Self::PodcastEpisode => "episode",
            Self::SoundEffect => "sound",
            Self::Other => "item",
            other => other.id(),
        }
    }

    /// Whether opening it shows what's inside, rather than playing it.
    pub const fn opens(self) -> bool {
        matches!(self, Self::Artist | Self::Album | Self::Playlist | Self::Podcast | Self::Genre | Self::Folder)
    }
}

/// Something named elsewhere: a track's artist or album.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub uri: String,
    pub item_id: String,
    pub provider: String,
    pub name: String,
    pub version: String,
    pub kind: MediaType,
    pub artists: Vec<Self>,
    pub album: Option<Box<Self>>,
    pub seconds: Option<f64>,
    pub year: Option<i64>,
    pub favorite: bool,
    pub available: bool,
    pub playable: bool,
    /// A playlist's or folder's: whether tracks can be added.
    pub editable: bool,
    /// A folder's address for browsing.
    pub path: Option<String>,
    /// Place in a playlist, as the server counts.
    pub position: Option<i64>,
    /// How far an episode or audiobook has been played.
    pub resume_seconds: Option<f64>,
    pub fully_played: bool,
}

impl Item {
    pub fn parse(v: &Value) -> Option<Self> {
        let name = some_text(v, "name").or_else(|| some_text(v, "title"))?;
        let nested = v.get("artists").and_then(Value::as_array);
        Some(Self {
            uri: text(v, "uri"),
            item_id: match v.get("item_id") {
                Some(Value::String(id)) => id.clone(),
                Some(Value::Number(id)) => id.to_string(),
                _ => String::new(),
            },
            provider: text(v, "provider"),
            name,
            version: text(v, "version"),
            kind: MediaType::parse(v.get("media_type").and_then(Value::as_str).unwrap_or_default()),
            artists: nested.into_iter().flatten().filter_map(Self::parse).collect(),
            album: v.get("album").and_then(Self::parse).map(Box::new),
            seconds: number(v, "duration").filter(|s| *s > 0.0),
            year: v.get("year").and_then(Value::as_i64).filter(|y| *y > 0),
            favorite: flag(v, "favorite"),
            available: v.get("available").and_then(Value::as_bool).unwrap_or(true),
            playable: v.get("is_playable").and_then(Value::as_bool).unwrap_or(true),
            editable: flag(v, "is_editable"),
            path: some_text(v, "path"),
            position: v.get("position").and_then(Value::as_i64),
            resume_seconds: number(v, "resume_position_ms").filter(|p| *p > 0.0).map(|p| p / 1000.0),
            fully_played: flag(v, "fully_played"),
        })
    }

    pub fn parse_list(v: &Value) -> Vec<Self> {
        v.as_array().into_iter().flatten().filter_map(Self::parse).collect()
    }

    /// Whether it's in the user's library, where it has a number of its own.
    pub fn in_library(&self) -> bool {
        self.provider == "library"
    }

    pub fn title(&self) -> String {
        if self.version.is_empty() { self.name.clone() } else { format!("{} ({})", self.name, self.version) }
    }

    pub fn artist_names(&self) -> String {
        self.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ")
    }

    /// The item as a line in a list: what tells rows apart first, details after.
    /// `mixed` lists say what each row is.
    pub fn label(&self, mixed: bool) -> String {
        let mut parts = vec![self.title()];
        if !self.artists.is_empty() {
            parts.push(self.artist_names());
        }
        if mixed && self.kind != MediaType::Folder {
            parts.push(self.kind.word().to_owned());
        }
        if self.kind == MediaType::Track
            && let Some(album) = &self.album
        {
            parts.push(album.name.clone());
        }
        if let Some(year) = self.year {
            parts.push(year.to_string());
        }
        if let Some(seconds) = self.seconds {
            parts.push(duration(seconds));
        }
        if self.fully_played {
            parts.push("played".into());
        } else if let Some(resume) = self.resume_seconds {
            parts.push(format!("played up to {}", duration(resume)));
        }
        if self.favorite {
            parts.push("favorite".into());
        }
        if !self.available {
            parts.push("unavailable".into());
        }
        parts.join(", ")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlayState {
    Playing,
    Paused,
    #[default]
    Idle,
}

impl PlayState {
    fn parse(v: &Value, key: &str) -> Self {
        match v.get(key).and_then(Value::as_str) {
            Some("playing") => Self::Playing,
            Some("paused") => Self::Paused,
            _ => Self::Idle,
        }
    }

    pub const fn word(self) -> &'static str {
        match self {
            Self::Playing => "playing",
            Self::Paused => "paused",
            Self::Idle => "stopped",
        }
    }
}

/// A position that moves on by itself while playing.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Position {
    seconds: f64,
    at: Option<f64>,
    speed: f64,
}

impl Position {
    pub fn seconds(&self, state: PlayState) -> f64 {
        match self.at {
            Some(at) if state == PlayState::Playing => self.seconds + (now() - at).max(0.0) * self.speed,
            _ => self.seconds,
        }
        .max(0.0)
    }

    pub fn jump(seconds: f64) -> Self {
        Self { seconds, at: Some(now()), speed: 1.0 }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Player {
    pub id: String,
    pub name: String,
    pub available: bool,
    pub hidden: bool,
    pub state: PlayState,
    pub powered: Option<bool>,
    pub can_power: bool,
    pub volume: Option<u8>,
    pub muted: bool,
    pub group_volume: Option<u8>,
    pub members: Vec<String>,
    /// Members that are always part of it.
    pub fixed_members: Vec<String>,
    pub can_group_with: Vec<String>,
    pub synced_to: Option<String>,
    pub active_group: Option<String>,
    pub active_source: Option<String>,
    /// What plays: title, artist and album, for any source.
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub seconds: Option<f64>,
    pub position: Position,
    pub needs_setup: bool,
    pub sleep_at: Option<f64>,
    /// The protocol connections behind it, by which this computer's player is found.
    pub protocols: Vec<String>,
}

impl Player {
    pub fn parse(v: &Value) -> Option<Self> {
        let media = v.get("current_media").filter(|m| m.is_object()).unwrap_or(&Value::Null);
        let id = some_text(v, "player_id")?;
        // Newer servers list every connection; older ones only those it can play through.
        let ids = |list: &str, id: &'static str| {
            let entries = v.get(list).and_then(Value::as_array).cloned().unwrap_or_default();
            entries.into_iter().filter_map(move |p| some_text(&p, id))
        };
        let from_media = number(media, "elapsed_time");
        let source = if from_media.is_some() { media } else { v };
        Some(Self {
            name: some_text(v, "name").or_else(|| some_text(v, "display_name")).unwrap_or_else(|| id.clone()),
            id,
            available: flag(v, "available") && v.get("enabled").and_then(Value::as_bool).unwrap_or(true),
            hidden: flag(v, "hide_in_ui"),
            state: PlayState::parse(v, "playback_state"),
            powered: v.get("powered").and_then(Value::as_bool),
            can_power: some_text(v, "power_control").is_some_and(|c| c != "none"),
            volume: level(v, "volume_level"),
            muted: flag(v, "volume_muted"),
            group_volume: level(v, "group_volume"),
            members: list(v, "group_members"),
            fixed_members: list(v, "static_group_members"),
            can_group_with: list(v, "can_group_with"),
            synced_to: some_text(v, "synced_to"),
            active_group: some_text(v, "active_group"),
            active_source: some_text(v, "active_source"),
            title: some_text(media, "title"),
            artist: some_text(media, "artist"),
            album: some_text(media, "album"),
            seconds: number(media, "duration").filter(|s| *s > 0.0),
            position: Position {
                seconds: number(source, "elapsed_time").unwrap_or(0.0),
                at: number(source, "elapsed_time_last_updated"),
                speed: 1.0,
            },
            needs_setup: flag(v, "needs_setup"),
            sleep_at: number(v, "sleep_timer_expires_at"),
            protocols: ids("protocols", "protocol_id").chain(ids("output_protocols", "output_protocol_id")).collect(),
        })
    }

    /// Whether it plays together with others as one.
    pub fn is_group(&self) -> bool {
        self.members.iter().any(|m| *m != self.id)
    }

    /// The volume a user means: the group's, when it leads one.
    pub fn shown_volume(&self) -> Option<u8> {
        if self.is_group() { self.group_volume.or(self.volume) } else { self.volume }
    }

    /// "Title by Artist", if something is loaded.
    pub fn now_playing(&self) -> Option<String> {
        let title = self.title.as_ref()?;
        Some(match &self.artist {
            Some(artist) => format!("{title} by {artist}"),
            None => title.clone(),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Repeat {
    #[default]
    Off,
    One,
    All,
}

impl Repeat {
    pub const ALL: [Self; 3] = [Self::Off, Self::One, Self::All];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::One => "one",
            Self::All => "all",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::One => "This track",
            Self::All => "Whole queue",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Queue {
    pub id: String,
    pub name: String,
    pub count: usize,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub autoplay: bool,
    pub current_index: Option<usize>,
    pub current_item_id: Option<String>,
    pub current: Option<Item>,
    /// What a radio station says is on.
    pub seconds: Option<f64>,
    pub position: Position,
    pub state: PlayState,
}

impl Queue {
    pub fn parse(v: &Value) -> Option<Self> {
        let current = v.get("current_item").filter(|c| c.is_object());
        Some(Self {
            id: some_text(v, "queue_id")?,
            name: text(v, "display_name"),
            count: v.get("items").and_then(Value::as_u64).unwrap_or(0) as usize,
            shuffle: flag(v, "shuffle_enabled"),
            repeat: match v.get("repeat_mode").and_then(Value::as_str) {
                Some("one") => Repeat::One,
                Some("all") => Repeat::All,
                _ => Repeat::Off,
            },
            autoplay: flag(v, "autoplay_enabled") || flag(v, "dont_stop_the_music_enabled"),
            current_index: v.get("current_index").and_then(Value::as_u64).map(|i| i as usize),
            current_item_id: current.and_then(|c| some_text(c, "queue_item_id")),
            current: current.and_then(|c| c.get("media_item")).and_then(Item::parse),
            seconds: current.and_then(|c| number(c, "duration")).filter(|s| *s > 0.0),
            position: Position {
                seconds: number(v, "elapsed_time").unwrap_or(0.0),
                at: number(v, "elapsed_time_last_updated"),
                speed: number(v, "playback_speed").filter(|s| *s > 0.0).unwrap_or(1.0),
            },
            state: PlayState::parse(v, "state"),
        })
    }

    /// Takes a `queue_time_updated` event: the position alone.
    pub fn set_elapsed(&mut self, seconds: f64) {
        self.position = Position { speed: self.position.speed, ..Position::jump(seconds) };
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct QueueItem {
    pub id: String,
    pub name: String,
    pub seconds: Option<f64>,
    pub available: bool,
    pub media: Option<Item>,
}

impl QueueItem {
    pub fn parse(v: &Value) -> Option<Self> {
        Some(Self {
            id: some_text(v, "queue_item_id")?,
            name: text(v, "name"),
            seconds: number(v, "duration").filter(|s| *s > 0.0),
            available: v.get("available").and_then(Value::as_bool).unwrap_or(true),
            media: v.get("media_item").and_then(Item::parse),
        })
    }

    pub fn label(&self) -> String {
        let mut label = match &self.media {
            Some(item) => item.label(false),
            None => match self.seconds {
                Some(seconds) => format!("{}, {}", self.name, duration(seconds)),
                None => self.name.clone(),
            },
        };
        if !self.available {
            label.push_str(", unavailable");
        }
        label
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn lengths_read_as_lengths() {
        assert_eq!(duration(225.0), "3 min 45 sec");
        assert_eq!(duration(3600.0), "1 hr");
        assert_eq!(duration(0.0), "0 sec");
        assert_eq!(duration(f64::NAN), "0 sec");
    }

    #[test]
    fn a_track_reads_name_first() {
        let track = Item::parse(&json!({
            "item_id": 12, "provider": "library", "name": "So What", "version": "Live", "media_type": "track",
            "uri": "library://track/12", "duration": 545, "favorite": true,
            "artists": [{"name": "Miles Davis", "media_type": "artist", "item_id": "1"}],
            "album": {"name": "Kind of Blue", "media_type": "album"},
        }))
        .unwrap();
        assert_eq!(track.item_id, "12");
        assert_eq!(track.label(false), "So What (Live), Miles Davis, Kind of Blue, 9 min 5 sec, favorite");
        assert_eq!(track.label(true), "So What (Live), Miles Davis, track, Kind of Blue, 9 min 5 sec, favorite");
    }

    #[test]
    fn nulls_and_unknown_kinds_are_survived() {
        let item = Item::parse(&json!({
            "name": "X", "media_type": "hologram", "artists": null, "album": null, "duration": null, "favorite": null,
        }))
        .unwrap();
        assert_eq!(item.kind, MediaType::Other);
        assert_eq!(item.label(false), "X");
        assert!(Item::parse(&json!({"name": null})).is_none());
    }

    #[test]
    fn a_group_leader_shows_the_group_volume() {
        let player = Player::parse(&json!({
            "player_id": "a", "name": "Living room", "available": true, "volume_level": 20, "group_volume": 45,
            "group_members": ["a", "b"], "playback_state": "playing",
            "current_media": {"title": "T", "artist": "A", "elapsed_time": 5, "elapsed_time_last_updated": null},
        }))
        .unwrap();
        assert!(player.is_group());
        assert_eq!(player.shown_volume(), Some(45));
        assert_eq!(player.now_playing().as_deref(), Some("T by A"));
        assert_eq!(player.position.seconds(player.state), 5.0);
        let alone = Player { members: vec!["a".into()], ..player };
        assert_eq!(alone.shown_volume(), Some(20));
    }

    #[test]
    fn the_position_moves_only_while_playing() {
        let position = Position { seconds: 10.0, at: Some(now() - 5.0), speed: 2.0 };
        assert!((position.seconds(PlayState::Playing) - 20.0).abs() < 0.5);
        assert_eq!(position.seconds(PlayState::Paused), 10.0);
    }
}
