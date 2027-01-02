//! What the server sends, as much of it as the app uses.
//!
//! Read field by field, so that a value missing, null or new in another server
//! version costs that value and not the whole list.

use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

fn text(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn some_text(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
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
    items
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}

/// A length for screen readers and eyes: "3 min 45 sec". "3:45" reads as a time of day.
pub fn duration(seconds: f64) -> String {
    let total = if seconds.is_finite() {
        seconds.max(0.0).round() as u64
    } else {
        0
    };
    let (h, m, s) = (total / 3600, total / 60 % 60, total % 60);
    let mut parts = Vec::new();
    if h > 0 {
        parts.push(tr!("{h} hr", h));
    }
    if m > 0 {
        parts.push(tr!("{m} min", m));
    }
    if s > 0 || parts.is_empty() {
        parts.push(tr!("{s} sec", s));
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
    pub fn word(self) -> &'static str {
        match self {
            Self::Radio => tr!("radio station"),
            Self::PodcastEpisode => tr!("episode"),
            Self::SoundEffect => tr!("sound"),
            Self::Other => tr!("item"),
            Self::Artist => tr!("artist"),
            Self::Album => tr!("album"),
            Self::Track => tr!("track"),
            Self::Playlist => tr!("playlist"),
            Self::Audiobook => tr!("audiobook"),
            Self::Podcast => tr!("podcast"),
            Self::Genre => tr!("genre"),
            Self::Folder => tr!("folder"),
        }
    }

    /// Whether opening it shows what's inside, rather than playing it.
    pub const fn opens(self) -> bool {
        matches!(
            self,
            Self::Artist
                | Self::Album
                | Self::Playlist
                | Self::Podcast
                | Self::Genre
                | Self::Folder
        )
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
    /// The providers that have it, by ID.
    pub sources: Vec<String>,
    /// The best sound any of them has: "FLAC 44.1 kHz 16 bit".
    pub quality: Option<String>,
    pub track_number: Option<i64>,
    pub disc_number: Option<i64>,
    /// What the server calls its picture, or that of the album a track is on.
    pub image: Option<String>,
}

/// The cover or photo of `v`, out of the pictures the server can give.
fn image(v: &Value) -> Option<String> {
    let id = |image: &Value| some_text(image, "proxy_id");
    let all = v
        .get("metadata")
        .and_then(|m| m.get("images"))
        .and_then(Value::as_array);
    let cover = all
        .into_iter()
        .flatten()
        .filter(|i| i.get("type").and_then(Value::as_str) == Some("thumb"))
        .find_map(id);
    cover
        .or_else(|| id(v.get("image")?))
        .or_else(|| image(v.get("album")?))
}

/// Words for an audio format, with a rank to choose the best by. `None` while the server doesn't know it.
fn quality(format: &Value) -> Option<((bool, i64, i64), String)> {
    let known = |key| some_text(format, key).filter(|c| c != "?");
    let file = known("content_type")?;
    // Files like these hold sound of either kind, with loss or without.
    let codec = if ["m4a", "mp4", "mp4a", "m4b"].contains(&file.as_str()) {
        known("codec_type").unwrap_or(file)
    } else {
        file
    };
    let value = |key| format.get(key).and_then(Value::as_i64).unwrap_or(0);
    let lossless = [
        "flac", "alac", "wav", "aiff", "dsf", "ape", "wv", "wavpack", "tak",
    ]
    .contains(&codec.as_str());
    let name = codec.to_uppercase();
    let (rate, depth, bits) = (value("sample_rate"), value("bit_depth"), value("bit_rate"));
    Some(if lossless {
        (
            (true, rate, depth),
            format!("{name} {} kHz {depth} bit", rate as f64 / 1000.0),
        )
    } else if bits > 0 {
        ((false, bits, 0), format!("{name} {bits} kbps"))
    } else {
        ((false, 0, 0), name)
    })
}

impl Item {
    pub fn parse(v: &Value) -> Option<Self> {
        let name = some_text(v, "name")
            .or_else(|| some_text(v, "title"))?
            .trim()
            .to_owned();
        let nested = v.get("artists").and_then(Value::as_array);
        let mappings = || {
            v.get("provider_mappings")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
        };
        let best = mappings()
            .filter_map(|m| quality(m.get("audio_format")?))
            .max_by_key(|(rank, _)| *rank);
        let count = |key| v.get(key).and_then(Value::as_i64).filter(|n| *n > 0);
        // A genre isn't something that plays, and the server says that none is available.
        let genre = v.get("media_type").and_then(Value::as_str) == Some("genre");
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
            kind: MediaType::parse(
                v.get("media_type")
                    .and_then(Value::as_str)
                    .unwrap_or_default(),
            ),
            artists: nested
                .into_iter()
                .flatten()
                .filter_map(Self::parse)
                .collect(),
            album: v.get("album").and_then(Self::parse).map(Box::new),
            seconds: number(v, "duration").filter(|s| *s > 0.0),
            year: v.get("year").and_then(Value::as_i64).filter(|y| *y > 0),
            favorite: flag(v, "favorite"),
            available: genre || v.get("available").and_then(Value::as_bool).unwrap_or(true),
            playable: v
                .get("is_playable")
                .and_then(Value::as_bool)
                .unwrap_or(true),
            editable: flag(v, "is_editable"),
            path: some_text(v, "path"),
            position: v.get("position").and_then(Value::as_i64),
            resume_seconds: number(v, "resume_position_ms")
                .filter(|p| *p > 0.0)
                .map(|p| p / 1000.0),
            fully_played: flag(v, "fully_played"),
            sources: mappings()
                .filter_map(|m| some_text(m, "provider_instance"))
                .collect(),
            quality: best.map(|(_, words)| words),
            track_number: count("track_number"),
            disc_number: count("disc_number"),
            image: image(v),
        })
    }

    pub fn parse_list(v: &Value) -> Vec<Self> {
        v.as_array()
            .into_iter()
            .flatten()
            .filter_map(Self::parse)
            .collect()
    }

    /// Whether it's in the user's library, where it has a number of its own.
    pub fn in_library(&self) -> bool {
        self.provider == "library"
    }

    /// Whether it's a playlist of Music Assistant's own, not one a music service has.
    pub fn is_own_playlist(&self) -> bool {
        self.kind == MediaType::Playlist
            && self.in_library()
            && self.sources.iter().any(|s| s.starts_with("builtin"))
    }

    /// Whether the server keeps how far it was played, and can play it faster or slower.
    pub const fn is_spoken(&self) -> bool {
        matches!(self.kind, MediaType::Audiobook | MediaType::PodcastEpisode)
    }

    pub fn title(&self) -> String {
        if self.version.is_empty() {
            self.name.clone()
        } else {
            format!("{} ({})", self.name, self.version)
        }
    }

    pub fn artist_names(&self) -> String {
        self.artists
            .iter()
            .map(|a| a.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// "track 3", or "disc 2 track 3" from the second disc on.
    pub fn number(&self) -> Option<String> {
        let track = self.track_number?;
        Some(match self.disc_number {
            Some(disc) if disc > 1 => tr!("disc {disc} track {track}", disc, track),
            _ => tr!("track {track}", track),
        })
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

    pub fn word(self) -> &'static str {
        match self {
            Self::Playing => tr!("playing"),
            Self::Paused => tr!("paused"),
            Self::Idle => tr!("stopped"),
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
            Some(at) if state == PlayState::Playing => {
                self.seconds + (now() - at).max(0.0) * self.speed
            }
            _ => self.seconds,
        }
        .max(0.0)
    }

    pub const fn speed(&self) -> f64 {
        self.speed
    }

    pub fn jump(seconds: f64) -> Self {
        Self {
            seconds,
            at: Some(now()),
            speed: 1.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Player {
    pub id: String,
    pub name: String,
    pub available: bool,
    pub hidden: bool,
    /// A group somebody set up for good, not a speaker that others joined.
    pub is_permanent_group: bool,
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
        let media = v
            .get("current_media")
            .filter(|m| m.is_object())
            .unwrap_or(&Value::Null);
        let id = some_text(v, "player_id")?;
        // Newer servers list every connection; older ones only those it can play through.
        let ids = |list: &str, id: &'static str| {
            let entries = v
                .get(list)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            entries.into_iter().filter_map(move |p| some_text(&p, id))
        };
        let from_media = number(media, "elapsed_time");
        let source = if from_media.is_some() { media } else { v };
        Some(Self {
            name: some_text(v, "name")
                .or_else(|| some_text(v, "display_name"))
                .unwrap_or_else(|| id.clone()),
            id,
            available: flag(v, "available")
                && v.get("enabled").and_then(Value::as_bool).unwrap_or(true),
            hidden: flag(v, "hide_in_ui"),
            is_permanent_group: some_text(v, "type").is_some_and(|t| t == "group"),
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
            protocols: ids("protocols", "protocol_id")
                .chain(ids("output_protocols", "output_protocol_id"))
                .collect(),
        })
    }

    /// Whether it plays together with others as one.
    pub fn is_group(&self) -> bool {
        self.members.iter().any(|m| *m != self.id)
    }

    /// The volume a user means: the group's, when it leads one.
    pub fn shown_volume(&self) -> Option<u8> {
        if self.is_group() {
            self.group_volume.or(self.volume)
        } else {
            self.volume
        }
    }

    /// "Title by Artist", if something is loaded.
    pub fn now_playing(&self) -> Option<String> {
        let title = self.title.as_ref()?;
        Some(match &self.artist {
            Some(artist) => tr!("{title} by {artist}", title, artist),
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

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => tr!("Off"),
            Self::One => tr!("This track"),
            Self::All => tr!("Whole queue"),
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
    pub crossfade: bool,
    /// Whether crossfade can be turned on with the way the player plays now.
    pub can_crossfade: bool,
    pub current_index: Option<usize>,
    pub current_item_id: Option<String>,
    pub current: Option<Item>,
    /// The picture of what plays, as the server calls it.
    pub image: Option<String>,
    /// The sound of what plays as its source has it: "OGG 320 kbps". Players get it converted.
    pub quality: Option<String>,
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
            crossfade: flag(v, "crossfade_enabled"),
            // A server that doesn't say whether it's on has no command for it either.
            can_crossfade: v.get("crossfade_enabled").is_some()
                && v.get("crossfade_available")
                    .and_then(Value::as_bool)
                    .unwrap_or(true),
            current_index: v
                .get("current_index")
                .and_then(Value::as_u64)
                .map(|i| i as usize),
            current_item_id: current.and_then(|c| some_text(c, "queue_item_id")),
            current: current
                .and_then(|c| c.get("media_item"))
                .and_then(Item::parse),
            image: current.and_then(|c| image(c).or_else(|| image(c.get("media_item")?))),
            quality: current
                .and_then(|c| quality(c.get("streamdetails")?.get("audio_format")?))
                .map(|(_, words)| words),
            seconds: current
                .and_then(|c| number(c, "duration"))
                .filter(|s| *s > 0.0),
            position: Position {
                seconds: number(v, "elapsed_time").unwrap_or(0.0),
                at: number(v, "elapsed_time_last_updated"),
                speed: number(v, "playback_speed")
                    .filter(|s| *s > 0.0)
                    .unwrap_or(1.0),
            },
            state: PlayState::parse(v, "state"),
        })
    }

    /// Takes a `queue_time_updated` event: the position alone.
    pub fn set_elapsed(&mut self, seconds: f64) {
        self.position = Position {
            speed: self.position.speed,
            ..Position::jump(seconds)
        };
    }
}

/// How a queue goes from one track to the next when crossfade is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fade {
    /// The way set for all queues.
    Global,
    Standard,
    Smart,
}

impl Fade {
    pub fn id(self) -> &'static str {
        match self {
            Self::Global => "global",
            Self::Standard => "standard_crossfade",
            Self::Smart => "smart_crossfade",
        }
    }

    fn from_id(id: &str) -> Option<Self> {
        [Self::Global, Self::Standard, Self::Smart]
            .into_iter()
            .find(|fade| fade.id() == id)
    }

    /// The way set in the settings of a queue, or in those for all queues.
    pub fn parse(config: &Value) -> Option<Self> {
        Self::from_id(setting(config, "crossfade_mode")?.get("value")?.as_str()?)
    }

    /// The ways to choose from, in the settings of a queue. Smart isn't there if the server can't do it.
    pub fn choices(config: &Value) -> Vec<Self> {
        setting(config, "crossfade_mode")
            .and_then(|entry| entry.get("options")?.as_array())
            .into_iter()
            .flatten()
            .filter(|option| !flag(option, "disabled"))
            .filter_map(|option| Self::from_id(option.get("value")?.as_str()?))
            .collect()
    }
}

/// The length of a standard crossfade, in seconds, in the settings for all queues.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FadeLength {
    pub seconds: i32,
    pub min: i32,
    pub max: i32,
}

impl FadeLength {
    pub fn parse(config: &Value) -> Option<Self> {
        let entry = setting(config, "crossfade_duration")?;
        let whole = |v: &Value| v.as_i64().and_then(|n| i32::try_from(n).ok());
        let range = entry.get("range")?;
        Some(Self {
            seconds: whole(entry.get("value")?)?,
            min: whole(range.get(0)?)?,
            max: whole(range.get(1)?)?,
        })
    }
}

/// One setting in what the server's `config/…/get` commands answer.
fn setting<'a>(config: &'a Value, key: &str) -> Option<&'a Value> {
    config.get("values")?.get(key)
}

#[derive(Debug, Clone, PartialEq)]
pub struct QueueItem {
    pub id: String,
    pub name: String,
    pub seconds: Option<f64>,
    pub available: bool,
    pub media: Option<Item>,
    /// What the server calls its picture.
    pub image: Option<String>,
}

impl QueueItem {
    pub fn parse(v: &Value) -> Option<Self> {
        Some(Self {
            id: some_text(v, "queue_item_id")?,
            name: text(v, "name"),
            seconds: number(v, "duration").filter(|s| *s > 0.0),
            available: v.get("available").and_then(Value::as_bool).unwrap_or(true),
            media: v.get("media_item").and_then(Item::parse),
            image: image(v).or_else(|| image(v.get("media_item")?)),
        })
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
    fn nulls_and_unknown_kinds_are_survived() {
        let item = Item::parse(&json!({
            "name": "X", "media_type": "hologram", "artists": null, "album": null, "duration": null, "favorite": null,
        }))
        .unwrap();
        assert_eq!(item.kind, MediaType::Other);
        assert_eq!(item.title(), "X");
        assert!(Item::parse(&json!({"name": null})).is_none());
    }

    #[test]
    fn a_queue_knows_the_sound_of_the_source_it_plays() {
        let sound = |format: Value| {
            let item = json!({"queue_item_id": "i", "streamdetails": {"audio_format": format}});
            Queue::parse(&json!({"queue_id": "a", "current_item": item}))
                .unwrap()
                .quality
        };
        let lossy = json!({"content_type": "ogg", "codec_type": "vorbis", "sample_rate": 44100, "bit_depth": 16, "bit_rate": 320});
        assert_eq!(sound(lossy).as_deref(), Some("OGG 320 kbps"));
        let lossless = json!({"content_type": "m4a", "codec_type": "alac", "sample_rate": 48000, "bit_depth": 24, "bit_rate": 0});
        assert_eq!(sound(lossless).as_deref(), Some("ALAC 48 kHz 24 bit"));
        assert_eq!(sound(json!({"content_type": "?"})), None);
        let waiting =
            json!({"queue_id": "a", "current_item": {"queue_item_id": "i", "streamdetails": null}});
        assert_eq!(Queue::parse(&waiting).unwrap().quality, None);
    }

    #[test]
    fn crossfade_can_be_turned_on_only_where_the_server_says_so() {
        let queue = |more: Value| {
            let mut queue = json!({"queue_id": "a"});
            queue
                .as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            Queue::parse(&queue).unwrap()
        };
        assert!(!queue(json!({})).can_crossfade);
        assert!(queue(json!({"crossfade_enabled": false})).can_crossfade);
        let on = queue(json!({"crossfade_enabled": true, "crossfade_available": false}));
        assert!(on.crossfade && !on.can_crossfade);
    }

    #[test]
    fn crossfade_settings_are_read() {
        let config = json!({"values": {
            "crossfade_mode": {"value": "global", "options": [
                {"value": "standard_crossfade", "disabled": false},
                {"value": "smart_crossfade", "disabled": true},
                {"value": "global", "disabled": false},
                {"value": "something_new", "disabled": false},
            ]},
            "crossfade_duration": {"value": 8, "range": [3, 15]},
        }});
        assert_eq!(Fade::parse(&config), Some(Fade::Global));
        assert_eq!(Fade::choices(&config), [Fade::Standard, Fade::Global]);
        let length = FadeLength::parse(&config).unwrap();
        assert_eq!((length.seconds, length.min, length.max), (8, 3, 15));
        assert_eq!(Fade::parse(&json!({})), None);
        assert_eq!(FadeLength::parse(&json!({"values": {}})), None);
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
        let alone = Player {
            members: vec!["a".into()],
            ..player
        };
        assert_eq!(alone.shown_volume(), Some(20));
    }

    #[test]
    fn the_position_moves_only_while_playing() {
        let position = Position {
            seconds: 10.0,
            at: Some(now() - 5.0),
            speed: 2.0,
        };
        assert!((position.seconds(PlayState::Playing) - 20.0).abs() < 0.5);
        assert_eq!(position.seconds(PlayState::Paused), 10.0);
    }
}
