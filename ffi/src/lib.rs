//! monsun-core as the iOS app sees it: plain records, a session object that keeps the players and
//! queues up to date and tells a listener when they change, and the commands. UniFFI makes the
//! Swift side; see `ios/build-core.sh`.
//!
//! Everything that waits on the network is `async` here, and `async` in Swift. The work runs on
//! monsun-core's own runtime, so it doesn't matter which executor awaits it.

use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use monsun_core::api::{self, ApiError, Client};
use monsun_core::library::{self, Entry, Query, Source};
use monsun_core::live::{Changed, Live};
use monsun_core::model::{self, Item, PlayState, Player, Queue, QueueItem, Repeat};
use monsun_core::order::Order;
use monsun_core::player::{self as local, LocalPlayer};
use monsun_core::session::{Session, Update};
use monsun_core::{auth, discovery, i18n};
use serde_json::{Value, json};
use url::Url;

uniffi::setup_scaffolding!();

/// How many queue items are read at most: a phone shows a long queue one screen at a time.
const QUEUE_LIMIT: usize = 1000;
const QUEUE_PAGE: usize = 200;

// ---------------------------------------------------------------------------------------------
// Errors

#[derive(Debug, uniffi::Error)]
#[uniffi(flat_error)]
pub enum MonsunError {
    /// Not connected now; it tries again by itself.
    NotConnected,
    /// The saved sign-in is no longer good.
    SignInExpired,
    /// Anything else, in words to show.
    Failed(String),
}

impl fmt::Display for MonsunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotConnected => f.write_str(i18n::text("Not connected to Music Assistant")),
            Self::SignInExpired => f.write_str(i18n::text("The sign-in has expired")),
            Self::Failed(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for MonsunError {}

impl From<ApiError> for MonsunError {
    fn from(e: ApiError) -> Self {
        if e.is_auth() {
            Self::SignInExpired
        } else {
            Self::Failed(e.to_string())
        }
    }
}

type Result<T> = std::result::Result<T, MonsunError>;

// ---------------------------------------------------------------------------------------------
// Start-up

/// Chooses the language of monsun-core's texts, such as its errors: the one with this ID
/// ("pt-PT", "pt-BR", "en"), or the system's. Once, before anything else.
#[uniffi::export]
pub fn start_translations(language: Option<String>) {
    i18n::start(language.as_deref());
}

/// Sends the log to the console, where Xcode shows it. Once.
#[uniffi::export]
pub fn start_logging() {
    let filter = tracing_subscriber::EnvFilter::new("warn,monsun_core=info,monsun_ffi=info");
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false)
        .try_init();
}

/// Where the server at `server` has the picture `image`, at least `pixels` wide if it can be.
#[uniffi::export]
pub fn image_url(server: String, image: String, pixels: u32) -> Option<String> {
    let base = Url::parse(&server).ok()?;
    Some(api::image_url(&base, &image, pixels).to_string())
}

// ---------------------------------------------------------------------------------------------
// Finding a server and signing in

#[derive(Debug, Clone, uniffi::Record)]
pub struct FoundServer {
    pub name: String,
    pub url: String,
}

/// The Music Assistant servers on this network, looked for during `seconds`. Blocks: call it off
/// the main thread.
#[uniffi::export]
pub fn find_servers(seconds: u32) -> Vec<FoundServer> {
    discovery::find(Duration::from_secs(u64::from(seconds)))
        .unwrap_or_default()
        .into_iter()
        .map(|s| FoundServer {
            name: s.name,
            url: s.url,
        })
        .collect()
}

/// What a user typed ("192.168.1.5", "music.example.org/ma") as the server's address.
#[uniffi::export]
pub fn normalize_server_url(input: String) -> Result<String> {
    api::normalize_server_url(&input)
        .map(String::from)
        .map_err(MonsunError::Failed)
}

/// What a server is, and how it lets users sign in.
#[derive(Debug, Clone, uniffi::Record)]
pub struct ServerInfo {
    pub url: String,
    pub server_id: String,
    pub name: String,
    /// Whether it takes a Music Assistant user name and password.
    pub password: bool,
    /// The ways of signing in on a web page, such as Home Assistant's, by ID.
    pub browser_providers: Vec<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct SignedIn {
    pub url: String,
    pub server_id: String,
    pub name: String,
    pub token: String,
}

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

async fn connect(address: &str) -> Result<(Url, api::Connection)> {
    let url = api::normalize_server_url(address).map_err(MonsunError::Failed)?;
    let task = monsun_core::rt().spawn({
        let url = url.clone();
        async move { api::connect(&url).await }
    });
    let connection = task
        .await
        .map_err(|e| MonsunError::Failed(e.to_string()))??;
    Ok((url, connection))
}

fn server_info(
    url: &Url,
    connection: &api::Connection,
    providers: &[auth::Provider],
) -> ServerInfo {
    ServerInfo {
        url: url.to_string(),
        server_id: text(&connection.info, "server_id").unwrap_or_default(),
        name: text(&connection.info, "name").unwrap_or_else(|| "Music Assistant".into()),
        password: providers.iter().any(|p| !p.in_browser),
        browser_providers: providers
            .iter()
            .filter(|p| p.in_browser)
            .map(|p| p.id.clone())
            .collect(),
    }
}

/// Connects to the server at `address` and asks how to sign in.
#[uniffi::export]
pub async fn server_info_at(address: String) -> Result<ServerInfo> {
    let (url, connection) = connect(&address).await?;
    let client = connection.client.clone();
    let providers = monsun_core::rt()
        .spawn(async move { auth::providers(&client).await })
        .await
        .map_err(|e| MonsunError::Failed(e.to_string()))??;
    Ok(server_info(&url, &connection, &providers))
}

#[uniffi::export]
pub async fn sign_in_with_password(
    address: String,
    user: String,
    password: String,
) -> Result<SignedIn> {
    let (url, connection) = connect(&address).await?;
    let client = connection.client.clone();
    let token = monsun_core::rt()
        .spawn(async move { auth::password(&client, user.trim(), &password).await })
        .await
        .map_err(|e| MonsunError::Failed(e.to_string()))?
        .map_err(MonsunError::Failed)?;
    let info = server_info(&url, &connection, &[]);
    Ok(SignedIn {
        url: info.url,
        server_id: info.server_id,
        name: info.name,
        token,
    })
}

/// Opens a sign-in page. On iOS, in the system's sign-in sheet.
#[uniffi::export(with_foreign)]
pub trait PageOpener: Send + Sync {
    fn open_page(&self, url: String);
}

/// Signs in on the provider's page. The page comes back to a listener inside the app, which hands
/// over the sign-in; until then, this waits.
#[uniffi::export]
pub async fn sign_in_with_browser(
    address: String,
    provider: String,
    opener: Arc<dyn PageOpener>,
) -> Result<SignedIn> {
    let (url, connection) = connect(&address).await?;
    let client = connection.client.clone();
    let token = monsun_core::rt()
        .spawn(async move {
            auth::browser(&client, &provider, |url| opener.open_page(url.into())).await
        })
        .await
        .map_err(|e| MonsunError::Failed(e.to_string()))?
        .map_err(MonsunError::Failed)?;
    let info = server_info(&url, &connection, &[]);
    Ok(SignedIn {
        url: info.url,
        server_id: info.server_id,
        name: info.name,
        token,
    })
}

// ---------------------------------------------------------------------------------------------
// What the app shows

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum MediaKind {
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
    Other,
}

impl From<model::MediaType> for MediaKind {
    fn from(kind: model::MediaType) -> Self {
        use model::MediaType as M;
        match kind {
            M::Artist => Self::Artist,
            M::Album => Self::Album,
            M::Track => Self::Track,
            M::Playlist => Self::Playlist,
            M::Radio => Self::Radio,
            M::Audiobook => Self::Audiobook,
            M::Podcast => Self::Podcast,
            M::PodcastEpisode => Self::PodcastEpisode,
            M::Genre => Self::Genre,
            M::Folder => Self::Folder,
            M::SoundEffect | M::Other => Self::Other,
        }
    }
}

impl MediaKind {
    const fn core(self) -> model::MediaType {
        use model::MediaType as M;
        match self {
            Self::Artist => M::Artist,
            Self::Album => M::Album,
            Self::Track => M::Track,
            Self::Playlist => M::Playlist,
            Self::Radio => M::Radio,
            Self::Audiobook => M::Audiobook,
            Self::Podcast => M::Podcast,
            Self::PodcastEpisode => M::PodcastEpisode,
            Self::Genre => M::Genre,
            Self::Folder => M::Folder,
            Self::Other => M::Other,
        }
    }

    /// The server's name for it.
    const fn id(self) -> &'static str {
        self.core().id()
    }
}

/// Something to play or open.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct MediaItem {
    pub uri: String,
    pub item_id: String,
    pub provider: String,
    pub name: String,
    pub version: String,
    pub kind: MediaKind,
    /// The artists, for an album or a track.
    pub artists: String,
    pub album: Option<String>,
    pub seconds: Option<f64>,
    pub year: Option<i64>,
    pub favorite: bool,
    pub playable: bool,
    /// Whether it opens into a list rather than playing by itself.
    pub opens: bool,
    pub path: Option<String>,
    /// What the server calls its cover or photo: see [`image_url`].
    pub image: Option<String>,
}

impl From<&Item> for MediaItem {
    fn from(item: &Item) -> Self {
        Self {
            uri: item.uri.clone(),
            item_id: item.item_id.clone(),
            provider: item.provider.clone(),
            name: item.name.clone(),
            version: item.version.clone(),
            kind: item.kind.into(),
            artists: item.artist_names(),
            album: item.album.as_ref().map(|a| a.name.clone()),
            seconds: item.seconds,
            year: item.year,
            favorite: item.favorite,
            playable: item.playable && item.available,
            opens: item.kind.opens(),
            path: item.path.clone(),
            image: item.image.clone(),
        }
    }
}

impl MediaItem {
    /// Back to the core's item, with what the server needs to know it by.
    fn core(&self) -> Item {
        let mut v = json!({
            "uri": self.uri,
            "item_id": self.item_id,
            "provider": self.provider,
            "name": self.name,
            "version": self.version,
            "media_type": self.kind.id(),
            "favorite": self.favorite,
        });
        if let Some(path) = &self.path {
            v["path"] = path.as_str().into();
        }
        Item::parse(&v).unwrap_or_else(|| Item::parse(&json!({ "name": "?" })).expect("an item"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum PlaybackState {
    Playing,
    Paused,
    Idle,
}

impl From<PlayState> for PlaybackState {
    fn from(state: PlayState) -> Self {
        match state {
            PlayState::Playing => Self::Playing,
            PlayState::Paused => Self::Paused,
            PlayState::Idle => Self::Idle,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RepeatMode {
    Off,
    One,
    All,
}

impl From<Repeat> for RepeatMode {
    fn from(repeat: Repeat) -> Self {
        match repeat {
            Repeat::Off => Self::Off,
            Repeat::One => Self::One,
            Repeat::All => Self::All,
        }
    }
}

impl RepeatMode {
    const fn core(self) -> Repeat {
        match self {
            Self::Off => Repeat::Off,
            Self::One => Repeat::One,
            Self::All => Repeat::All,
        }
    }
}

/// A queue, as far as the player that plays it goes.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct QueueInfo {
    pub id: String,
    pub count: u32,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub current_index: Option<u32>,
    pub current_item_id: Option<String>,
    pub current: Option<MediaItem>,
    pub seconds: Option<f64>,
    pub elapsed: f64,
}

impl From<&Queue> for QueueInfo {
    fn from(q: &Queue) -> Self {
        Self {
            id: q.id.clone(),
            count: q.count as u32,
            shuffle: q.shuffle,
            repeat: q.repeat.into(),
            current_index: q.current_index.map(|i| i as u32),
            current_item_id: q.current_item_id.clone(),
            current: q.current.as_ref().map(MediaItem::from),
            seconds: q
                .seconds
                .or_else(|| q.current.as_ref().and_then(|c| c.seconds)),
            elapsed: q.position.seconds(q.state),
        }
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct QueueEntry {
    /// The queue's own ID for the entry, which commands about it take.
    pub id: String,
    pub name: String,
    pub seconds: Option<f64>,
    pub available: bool,
    pub media: Option<MediaItem>,
}

impl From<&QueueItem> for QueueEntry {
    fn from(item: &QueueItem) -> Self {
        Self {
            id: item.id.clone(),
            name: item.name.clone(),
            seconds: item.seconds,
            available: item.available,
            media: item.media.as_ref().map(MediaItem::from),
        }
    }
}

/// Another player, to choose one by.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PlayerRef {
    pub id: String,
    pub name: String,
    /// "Kitchen, playing Song by Ana".
    pub brief: String,
}

/// A player that is or can be in a group.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct GroupMember {
    pub id: String,
    pub name: String,
    pub member: bool,
    /// Always in the group: it can't be taken out.
    pub fixed: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PlayerInfo {
    pub id: String,
    pub name: String,
    pub state: PlaybackState,
    /// Whether it's on, if it can be turned on and off.
    pub powered: Option<bool>,
    pub volume: Option<u8>,
    pub muted: bool,
    /// Whether it's this phone's own player.
    pub is_this_device: bool,
    /// Whether it leads a group.
    pub is_group: bool,
    /// The player it joined, whose music it plays.
    pub leader: Option<PlayerRef>,
    pub can_leave: bool,
    /// The players in its group, itself left out.
    pub members: Vec<String>,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub seconds: Option<f64>,
    pub elapsed: f64,
    /// The queue it plays from, if it plays one.
    pub queue: Option<QueueInfo>,
    /// The cover of what plays: see [`image_url`].
    pub image: Option<String>,
    /// "playing Song by Ana, grouped with Bathroom".
    pub brief: String,
}

fn player_info(live: &Live, player: &Player, here: Option<&str>) -> PlayerInfo {
    let leader = live
        .follows(player)
        .then(|| live.leader(player))
        .map(|l| PlayerRef {
            id: l.id.clone(),
            name: l.name.clone(),
            brief: live.brief(l),
        });
    let queue = live.queue_of(player);
    PlayerInfo {
        id: player.id.clone(),
        name: player.name.clone(),
        state: live.leader(player).state.into(),
        powered: if player.can_power {
            player.powered
        } else {
            None
        },
        volume: player.shown_volume(),
        muted: player.muted,
        is_this_device: here == Some(player.id.as_str()),
        is_group: player.is_group(),
        leader,
        can_leave: live.can_leave(player),
        members: player
            .members
            .iter()
            .filter(|m| **m != player.id)
            .filter_map(|id| live.players.get(id))
            .map(|p| p.name.clone())
            .collect(),
        title: player.title.clone(),
        artist: player.artist.clone(),
        album: player.album.clone(),
        seconds: queue
            .and_then(|q| q.seconds.or_else(|| q.current.as_ref()?.seconds))
            .or(player.seconds),
        elapsed: queue.map_or_else(
            || player.position.seconds(player.state),
            |q| q.position.seconds(q.state),
        ),
        queue: queue.map(QueueInfo::from),
        image: queue.and_then(|q| {
            q.image
                .clone()
                .or_else(|| q.current.as_ref()?.image.clone())
        }),
        brief: live.brief(player),
    }
}

/// Where a list of things comes from.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum ListSource {
    Library {
        kind: MediaKind,
        favorites: bool,
    },
    RecentlyPlayed,
    InProgress,
    /// What an artist, album, playlist, podcast or genre has.
    Inside {
        item: MediaItem,
    },
    /// All of an artist's tracks.
    ArtistTracks {
        item: MediaItem,
    },
    Search {
        text: String,
        kind: Option<MediaKind>,
    },
    /// A music provider's own folders and categories, from a folder item's `path`; `None` is
    /// the list of providers.
    Browse {
        path: Option<String>,
    },
    /// The favorites of every kind, as shelves.
    Favorites,
    /// Every group of recommendations, as shelves.
    Discover,
    /// One group of recommendations.
    Row {
        provider: String,
        item_id: String,
    },
    /// Items that came with something else, such as a group of recommendations.
    Given {
        items: Vec<MediaItem>,
    },
    TopTracks {
        item: MediaItem,
    },
    SimilarArtists {
        item: MediaItem,
    },
    SimilarTracks {
        item: MediaItem,
    },
}

impl ListSource {
    fn core(&self) -> Source {
        match self {
            Self::Library { kind, favorites } => Source::Library {
                kind: kind.core(),
                favorites: *favorites,
            },
            Self::RecentlyPlayed => Source::RecentlyPlayed,
            Self::InProgress => Source::InProgress,
            Self::Inside { item } => Source::Inside(Box::new(item.core())),
            Self::ArtistTracks { item } => Source::ArtistTracks(Box::new(item.core())),
            Self::Search { text, kind } => Source::Search {
                text: text.clone(),
                kind: kind.map(MediaKind::core),
            },
            Self::Browse { path } => Source::Browse(path.clone()),
            Self::Favorites => Source::Favorites,
            Self::Discover => Source::Discover,
            Self::Row { provider, item_id } => Source::Row {
                provider: provider.clone(),
                item_id: item_id.clone(),
            },
            Self::Given { items } => Source::Given(items.iter().map(MediaItem::core).collect()),
            Self::TopTracks { item } => Source::TopTracks(Box::new(item.core())),
            Self::SimilarArtists { item } => Source::SimilarArtists(Box::new(item.core())),
            Self::SimilarTracks { item } => Source::SimilarTracks(Box::new(item.core())),
        }
    }

    /// The same as the core's, for the sources Swift can open.
    fn from_core(source: &Source) -> Option<Self> {
        Some(match source {
            Source::Library { kind, favorites } => Self::Library {
                kind: (*kind).into(),
                favorites: *favorites,
            },
            Source::RecentlyPlayed => Self::RecentlyPlayed,
            Source::InProgress => Self::InProgress,
            Source::Inside(item) => Self::Inside {
                item: MediaItem::from(item.as_ref()),
            },
            Source::ArtistTracks(item) => Self::ArtistTracks {
                item: MediaItem::from(item.as_ref()),
            },
            Source::Search { text, kind } => Self::Search {
                text: text.clone(),
                kind: kind.map(MediaKind::from),
            },
            Source::Browse(path) => Self::Browse { path: path.clone() },
            Source::Favorites => Self::Favorites,
            Source::Discover => Self::Discover,
            Source::Row { provider, item_id } => Self::Row {
                provider: provider.clone(),
                item_id: item_id.clone(),
            },
            Source::Given(items) => Self::Given {
                items: items.iter().map(MediaItem::from).collect(),
            },
            Source::TopTracks(item) => Self::TopTracks {
                item: MediaItem::from(item.as_ref()),
            },
            Source::SimilarArtists(item) => Self::SimilarArtists {
                item: MediaItem::from(item.as_ref()),
            },
            Source::SimilarTracks(item) => Self::SimilarTracks {
                item: MediaItem::from(item.as_ref()),
            },
            Source::Home => return None,
        })
    }
}

/// Items under a heading, such as one kind of what a search found, or a group of
/// recommendations.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Shelf {
    pub title: String,
    /// The first of them: a shelf holds a dozen.
    pub items: Vec<MediaItem>,
    /// All of them, when there are more than the shelf shows.
    pub all: Option<ListSource>,
}

impl From<&library::Shelf> for Shelf {
    fn from(shelf: &library::Shelf) -> Self {
        let all = shelf.entries.iter().find_map(|e| match e {
            Entry::Link { source, .. } => ListSource::from_core(source),
            Entry::Item(_) => None,
        });
        Self {
            title: shelf.title.clone(),
            items: shelf
                .entries
                .iter()
                .filter_map(Entry::item)
                .map(MediaItem::from)
                .collect(),
            all,
        }
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Page {
    pub items: Vec<MediaItem>,
    /// Where the next page starts, if there may be one.
    pub next: Option<u32>,
    /// For what has several kinds of things, such as a search, the items in groups instead.
    pub shelves: Vec<Shelf>,
}

/// What playing something does with the queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum PlayOption {
    /// What the user set on the server for that kind of item.
    Usual,
    Now,
    Next,
    Add,
    /// Instead of the whole queue.
    Replace,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum ConnectionState {
    Connecting,
    Connected {
        server_name: String,
        user_name: String,
    },
    /// Lost; it's being tried again.
    Lost {
        reason: String,
    },
    /// The saved sign-in is no longer good, and the session has ended.
    SignInExpired,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum LocalPlayerStatus {
    Connecting,
    Ready,
    Playing { format: String },
    NoSound { reason: String },
    Failed { reason: String },
    Stopped,
}

impl From<local::Status> for LocalPlayerStatus {
    fn from(status: local::Status) -> Self {
        match status {
            local::Status::Connecting => Self::Connecting,
            local::Status::Ready => Self::Ready,
            local::Status::Playing(format) => Self::Playing { format },
            local::Status::NoSound(reason) => Self::NoSound { reason },
            local::Status::Failed(reason) => Self::Failed { reason },
            local::Status::Stopped => Self::Stopped,
        }
    }
}

/// What the session tells the app. Called on a background thread.
#[uniffi::export(with_foreign)]
pub trait SessionListener: Send + Sync {
    fn connection_changed(&self, state: ConnectionState);
    /// The players or queues changed: read them again.
    fn players_changed(&self);
    /// The items of this queue changed.
    fn queue_items_changed(&self, queue_id: String);
    fn local_player_changed(&self, status: LocalPlayerStatus);
}

/// This phone as a Sendspin player.
#[derive(Debug, Clone, uniffi::Record)]
pub struct LocalPlayerSettings {
    pub name: String,
    pub volume: u8,
    pub muted: bool,
    /// Where it keeps its key, so the server knows it again.
    pub data_dir: String,
}

// ---------------------------------------------------------------------------------------------
// The session

#[derive(Default)]
struct State {
    client: Option<Client>,
    live: Option<Live>,
    /// The local player's ID on the server, once it has connected once.
    here: Option<String>,
}

/// Connected to a server and signed in, with what it says about its players and queues. It keeps
/// itself connected until it's dropped or `close` is called.
#[derive(uniffi::Object)]
pub struct MonsunSession {
    url: Url,
    token: String,
    state: Arc<Mutex<State>>,
    listener: Arc<dyn SessionListener>,
    session: Mutex<Option<Session>>,
    player: Mutex<Option<LocalPlayer>>,
    data_dir: Mutex<Option<PathBuf>>,
}

fn lock(state: &Mutex<State>) -> std::sync::MutexGuard<'_, State> {
    state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[uniffi::export]
impl MonsunSession {
    #[uniffi::constructor]
    pub fn new(
        url: String,
        token: String,
        listener: Arc<dyn SessionListener>,
    ) -> Result<Arc<Self>> {
        let url = Url::parse(&url).map_err(|e| MonsunError::Failed(e.to_string()))?;
        let this = Arc::new(Self {
            url: url.clone(),
            token: token.clone(),
            state: Arc::default(),
            listener: listener.clone(),
            session: Mutex::new(None),
            player: Mutex::new(None),
            data_dir: Mutex::new(None),
        });
        let state = this.state.clone();
        let session = Session::start(url, token, move |update| {
            on_update(&state, &listener, update)
        });
        *this
            .session
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(session);
        Ok(this)
    }

    /// Disconnects, and stops this phone's player.
    pub fn close(&self) {
        self.stop_local_player();
        self.session
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        let mut state = lock(&self.state);
        state.client = None;
        state.live = None;
    }

    /// The players to show, this phone's first, then by name.
    pub fn players(&self) -> Vec<PlayerInfo> {
        let state = lock(&self.state);
        let Some(live) = &state.live else {
            return Vec::new();
        };
        let here = state
            .here
            .as_deref()
            .and_then(|id| live.here(id))
            .map(|p| p.id.clone());
        live.shown(here.as_deref())
            .into_iter()
            .map(|p| player_info(live, p, here.as_deref()))
            .collect()
    }

    pub fn player(&self, id: String) -> Option<PlayerInfo> {
        let state = lock(&self.state);
        let live = state.live.as_ref()?;
        let here = state
            .here
            .as_deref()
            .and_then(|id| live.here(id))
            .map(|p| p.id.clone());
        live.players
            .get(&id)
            .map(|p| player_info(live, p, here.as_deref()))
    }

    /// This phone's own player, once the server knows it.
    pub fn this_device_player_id(&self) -> Option<String> {
        let state = lock(&self.state);
        let live = state.live.as_ref()?;
        live.here(state.here.as_deref()?).map(|p| p.id.clone())
    }

    /// The players `player_id` can join.
    pub fn joinable(&self, player_id: String) -> Vec<PlayerRef> {
        self.with_player(&player_id, |live, p| {
            live.joinable(p)
                .into_iter()
                .map(|t| player_ref(live, t))
                .collect()
        })
        .unwrap_or_default()
    }

    /// The players that are or can be in the group of `player_id`, or of the one it joined.
    pub fn group_members(&self, player_id: String) -> Vec<GroupMember> {
        self.with_player(&player_id, |live, p| {
            let leader = live.leader(p);
            live.group_candidates(leader)
                .into_iter()
                .map(|c| GroupMember {
                    id: c.id.clone(),
                    name: c.name.clone(),
                    member: leader.members.contains(&c.id),
                    fixed: leader.fixed_members.contains(&c.id),
                })
                .collect()
        })
        .unwrap_or_default()
    }

    /// The players the music of `player_id` can move to.
    pub fn movable_to(&self, player_id: String) -> Vec<PlayerRef> {
        let here = self.this_device_player_id();
        self.with_player(&player_id, |live, p| {
            live.movable_to(p, here.as_deref())
                .into_iter()
                .map(|t| player_ref(live, t))
                .collect()
        })
        .unwrap_or_default()
    }

    // -- Players ----------------------------------------------------------------------------

    pub async fn play_pause(&self, player_id: String) -> Result<()> {
        self.send("players/cmd/play_pause", json!({ "player_id": player_id }))
            .await
    }

    pub async fn play(&self, player_id: String) -> Result<()> {
        self.send("players/cmd/play", json!({ "player_id": player_id }))
            .await
    }

    pub async fn pause(&self, player_id: String) -> Result<()> {
        self.send("players/cmd/pause", json!({ "player_id": player_id }))
            .await
    }

    pub async fn stop(&self, player_id: String) -> Result<()> {
        self.send("players/cmd/stop", json!({ "player_id": player_id }))
            .await
    }

    pub async fn next(&self, player_id: String) -> Result<()> {
        self.send("players/cmd/next", json!({ "player_id": player_id }))
            .await
    }

    pub async fn previous(&self, player_id: String) -> Result<()> {
        self.send("players/cmd/previous", json!({ "player_id": player_id }))
            .await
    }

    pub async fn seek(&self, player_id: String, seconds: f64) -> Result<()> {
        let args = json!({ "player_id": player_id, "position": seconds.max(0.0) as i64 });
        self.send("players/cmd/seek", args).await
    }

    /// The group's volume, for a player that leads one.
    pub async fn set_volume(&self, player_id: String, volume: u8) -> Result<()> {
        let group = self
            .with_player(&player_id, |_, p| p.is_group())
            .unwrap_or(false);
        let command = if group {
            "players/cmd/group_volume"
        } else {
            "players/cmd/volume_set"
        };
        let args = json!({ "player_id": player_id, "volume_level": volume.min(100) });
        self.send(command, args).await
    }

    pub async fn set_muted(&self, player_id: String, muted: bool) -> Result<()> {
        let group = self
            .with_player(&player_id, |_, p| p.is_group())
            .unwrap_or(false);
        let command = if group {
            "players/cmd/group_volume_mute"
        } else {
            "players/cmd/volume_mute"
        };
        self.send(command, json!({ "player_id": player_id, "muted": muted }))
            .await
    }

    pub async fn set_power(&self, player_id: String, on: bool) -> Result<()> {
        let args = json!({ "player_id": player_id, "powered": on });
        self.send("players/cmd/power", args).await
    }

    /// Makes `player_id` play along with `leader_id`.
    pub async fn join(&self, player_id: String, leader_id: String) -> Result<()> {
        let args = json!({ "target_player": leader_id, "player_ids_to_add": [player_id] });
        self.send("players/cmd/set_members", args).await
    }

    /// Takes `player_id` out of its group, or breaks up the group it leads.
    pub async fn leave_group(&self, player_id: String) -> Result<()> {
        self.send("players/cmd/ungroup", json!({ "player_id": player_id }))
            .await
    }

    /// Adds and takes out players from the group of `leader_id`.
    pub async fn change_group(
        &self,
        leader_id: String,
        add: Vec<String>,
        remove: Vec<String>,
    ) -> Result<()> {
        if add.is_empty() && remove.is_empty() {
            return Ok(());
        }
        let args = json!({
            "target_player": leader_id,
            "player_ids_to_add": add,
            "player_ids_to_remove": remove,
        });
        self.send("players/cmd/set_members", args).await
    }

    /// Moves what `from_player_id` plays, with its queue, to `to_player_id`.
    pub async fn transfer(&self, from_player_id: String, to_player_id: String) -> Result<()> {
        let from = self
            .with_player(&from_player_id, |live, p| {
                live.queue_of(p).map(|q| q.id.clone())
            })
            .flatten()
            .ok_or_else(|| MonsunError::Failed(i18n::text("Nothing to move").into()))?;
        let args = json!({ "source_queue_id": from, "target_queue_id": to_player_id });
        self.send("player_queues/transfer", args).await
    }

    // -- Playing things ---------------------------------------------------------------------

    /// Plays `item` on `player_id`, through the queue it plays from. `radio` starts a radio of
    /// similar music instead.
    pub async fn play_item(
        &self,
        player_id: String,
        item: MediaItem,
        option: PlayOption,
        radio: bool,
    ) -> Result<()> {
        let queue = self.queue_id(&player_id);
        let mut args = json!({ "queue_id": queue, "media": item.uri });
        let option = match option {
            PlayOption::Usual => None,
            PlayOption::Now => Some("play"),
            PlayOption::Next => Some("next"),
            PlayOption::Add => Some("add"),
            PlayOption::Replace => Some("replace"),
        };
        if let Some(option) = option {
            args["option"] = option.into();
        }
        if radio {
            args["radio_mode"] = true.into();
        }
        self.send("player_queues/play_media", args).await
    }

    /// Plays the track at `index` of an album's or playlist's `tracks` and goes on through the
    /// rest, as a music app does when a track of an album is chosen.
    pub async fn play_from(
        &self,
        player_id: String,
        tracks: Vec<MediaItem>,
        index: u32,
    ) -> Result<()> {
        let queue = self.queue_id(&player_id);
        let index = (index as usize).min(tracks.len().saturating_sub(1));
        let uris: Vec<&str> = tracks[index..].iter().map(|t| t.uri.as_str()).collect();
        if uris.is_empty() {
            return Ok(());
        }
        let args = json!({ "queue_id": queue, "media": uris, "option": "replace" });
        self.send("player_queues/play_media", args).await
    }

    pub async fn set_favorite(&self, item: MediaItem, favorite: bool) -> Result<()> {
        let args = json!({ "item": item.uri, "favorite": favorite });
        self.send("music/favorites/set_item", args).await
    }

    // -- The queue --------------------------------------------------------------------------

    pub async fn queue_items(&self, queue_id: String) -> Result<Vec<QueueEntry>> {
        let client = self.client()?;
        let mut items = Vec::new();
        for offset in (0..QUEUE_LIMIT).step_by(QUEUE_PAGE) {
            let args = json!({ "queue_id": queue_id, "limit": QUEUE_PAGE, "offset": offset });
            let answer = client.call("player_queues/items", args).await?;
            let rows = answer.as_array().map_or(0, Vec::len);
            items.extend(
                answer
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(QueueItem::parse)
                    .map(|i| QueueEntry::from(&i)),
            );
            if rows < QUEUE_PAGE {
                break;
            }
        }
        Ok(items)
    }

    pub async fn play_queue_item(&self, queue_id: String, item_id: String) -> Result<()> {
        let args = json!({ "queue_id": queue_id, "index": item_id });
        self.send("player_queues/play_index", args).await
    }

    pub async fn remove_queue_item(&self, queue_id: String, item_id: String) -> Result<()> {
        let args = json!({ "queue_id": queue_id, "item_id_or_index": item_id });
        self.send("player_queues/delete_item", args).await
    }

    /// Moves an item `shift` places: up when negative.
    pub async fn move_queue_item(
        &self,
        queue_id: String,
        item_id: String,
        shift: i32,
    ) -> Result<()> {
        if shift == 0 {
            return Ok(());
        }
        let args = json!({ "queue_id": queue_id, "queue_item_id": item_id, "pos_shift": shift });
        self.send("player_queues/move_item", args).await
    }

    pub async fn clear_queue(&self, queue_id: String) -> Result<()> {
        self.send("player_queues/clear", json!({ "queue_id": queue_id }))
            .await
    }

    pub async fn set_shuffle(&self, queue_id: String, on: bool) -> Result<()> {
        let args = json!({ "queue_id": queue_id, "shuffle_enabled": on });
        self.send("player_queues/shuffle", args).await
    }

    pub async fn set_repeat(&self, queue_id: String, repeat: RepeatMode) -> Result<()> {
        let args = json!({ "queue_id": queue_id, "repeat_mode": repeat.core().id() });
        self.send("player_queues/repeat", args).await
    }

    // -- The library ------------------------------------------------------------------------

    /// Up to `limit` things from `source`, starting at `offset`.
    pub async fn list(&self, source: ListSource, offset: u32, limit: u32) -> Result<Page> {
        let client = self.client()?;
        let source = source.core();
        let order = source.orders().first().copied().unwrap_or(Order::Own);
        let listing = monsun_core::rt()
            .spawn(async move {
                library::list(
                    &client,
                    &source,
                    &Query::sorted(order),
                    offset as usize,
                    limit as usize,
                )
                .await
            })
            .await
            .map_err(|e| MonsunError::Failed(e.to_string()))??;
        Ok(Page {
            items: listing
                .entries
                .iter()
                .filter_map(Entry::item)
                .filter(|i| i.kind != model::MediaType::SoundEffect)
                .map(MediaItem::from)
                .collect(),
            next: listing.next.map(|n| n as u32),
            shelves: listing.shelves.iter().flatten().map(Shelf::from).collect(),
        })
    }

    /// The start screen: what to go on listening to, then the server's recommendations.
    pub async fn home(&self) -> Result<Vec<Shelf>> {
        let client = self.client()?;
        let shelves = monsun_core::rt()
            .spawn(async move {
                let (going_on, discover) = futures_util::join!(
                    library::going_on(&client),
                    library::discover(&client, false)
                );
                // Either one alone is still worth showing.
                let mut shelves = going_on.unwrap_or_default();
                shelves.extend(discover.unwrap_or_default());
                shelves
            })
            .await
            .map_err(|e| MonsunError::Failed(e.to_string()))?;
        Ok(shelves.iter().map(Shelf::from).collect())
    }

    /// The best match for `text` among artists, albums, playlists, tracks and radio stations,
    /// for playing something by voice. An exact name wins, in that order of kinds.
    pub async fn best_match(&self, text: String) -> Result<Option<MediaItem>> {
        let client = self.client()?;
        let wanted_text = text.clone();
        let found = monsun_core::rt()
            .spawn(async move { library::search_items(&client, &wanted_text).await })
            .await
            .map_err(|e| MonsunError::Failed(e.to_string()))??;
        let found: Vec<MediaItem> = found.iter().map(MediaItem::from).collect();
        let wanted = text.trim().to_lowercase();
        let rank = |item: &MediaItem| match item.kind {
            MediaKind::Artist => 0,
            MediaKind::Playlist => 1,
            MediaKind::Album => 2,
            MediaKind::Track => 3,
            MediaKind::Radio => 4,
            _ => 9,
        };
        let playable = found.into_iter().filter(|i| rank(i) < 9);
        let mut items: Vec<MediaItem> = playable.collect();
        items.sort_by_key(|i| (i.name.to_lowercase() != wanted, rank(i)));
        Ok(items.into_iter().next())
    }

    // -- This phone as a player -------------------------------------------------------------

    /// Starts this phone's Sendspin player, or restarts it with new settings.
    pub fn start_local_player(&self, settings: LocalPlayerSettings) {
        self.stop_local_player();
        let data_dir = PathBuf::from(&settings.data_dir);
        let _ = std::fs::create_dir_all(&data_dir);
        *self
            .data_dir
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(data_dir.clone());
        lock(&self.state).here = local::client_id(&data_dir);
        let listener = self.listener.clone();
        let state = self.state.clone();
        let dir = data_dir.clone();
        let player = LocalPlayer::start(
            local::Settings {
                server: self.url.clone(),
                token: self.token.clone(),
                name: settings.name,
                device: None,
                volume: settings.volume,
                muted: settings.muted,
                static_delay_ms: 0,
                data_dir,
                silent: false,
            },
            move |status| {
                // Its ID is there once it has connected for the first time.
                if matches!(status, local::Status::Ready) {
                    let id = local::client_id(&dir);
                    let changed = {
                        let mut state = lock(&state);
                        let changed = state.here != id;
                        state.here = id;
                        changed
                    };
                    if changed {
                        listener.players_changed();
                    }
                }
                listener.local_player_changed(status.into());
            },
            |_controls| {},
        );
        *self
            .player
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(player);
    }

    pub fn stop_local_player(&self) {
        let player = self
            .player
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        if let Some(player) = player {
            player.stop();
        }
    }
}

impl MonsunSession {
    fn client(&self) -> Result<Client> {
        lock(&self.state)
            .client
            .clone()
            .filter(Client::is_open)
            .ok_or(MonsunError::NotConnected)
    }

    async fn send(&self, command: &str, args: Value) -> Result<()> {
        let client = self.client()?;
        let command = command.to_owned();
        match client.call(&command, args).await {
            Ok(_) => Ok(()),
            Err(e) => {
                tracing::warn!("{command}: {e}");
                Err(e.into())
            }
        }
    }

    fn with_player<T>(&self, id: &str, read: impl FnOnce(&Live, &Player) -> T) -> Option<T> {
        let state = lock(&self.state);
        let live = state.live.as_ref()?;
        live.players.get(id).map(|p| read(live, p))
    }

    /// The queue that playing on `player_id` goes to: the one it plays from, or its leader's.
    fn queue_id(&self, player_id: &str) -> String {
        self.with_player(player_id, |live, p| {
            live.queue_of(p)
                .map_or_else(|| live.leader(p).id.clone(), |q| q.id.clone())
        })
        .unwrap_or_else(|| player_id.to_owned())
    }
}

impl Drop for MonsunSession {
    fn drop(&mut self) {
        self.close();
    }
}

fn player_ref(live: &Live, player: &Player) -> PlayerRef {
    PlayerRef {
        id: player.id.clone(),
        name: player.name.clone(),
        brief: live.brief(player),
    }
}

fn on_update(state: &Arc<Mutex<State>>, listener: &Arc<dyn SessionListener>, update: Update) {
    match update {
        Update::Connecting => listener.connection_changed(ConnectionState::Connecting),
        Update::Connected {
            client,
            server_name,
            user_name,
            ..
        } => {
            lock(state).client = Some(client.clone());
            listener.connection_changed(ConnectionState::Connected {
                server_name,
                user_name,
            });
            // The players and queues as they are now; events keep them up to date.
            monsun_core::rt().spawn(load_live(state.clone(), listener.clone(), client));
        }
        Update::Event(event) => {
            let changed = {
                let mut state = lock(state);
                match state.live.as_mut() {
                    Some(live) => live.apply(&event),
                    None => Changed::Nothing,
                }
            };
            match changed {
                Changed::Nothing => {}
                Changed::State => listener.players_changed(),
                Changed::QueueItems(id) => {
                    listener.players_changed();
                    listener.queue_items_changed(id);
                }
            }
        }
        Update::Lost(reason) => {
            lock(state).client = None;
            listener.connection_changed(ConnectionState::Lost { reason });
        }
        Update::SignInExpired => {
            lock(state).client = None;
            listener.connection_changed(ConnectionState::SignInExpired);
        }
    }
}

async fn load_live(state: Arc<Mutex<State>>, listener: Arc<dyn SessionListener>, client: Client) {
    let players = client.call("players/all", json!({})).await;
    let queues = client.call("player_queues/all", json!({})).await;
    match (players, queues) {
        (Ok(players), Ok(queues)) => {
            lock(&state).live = Some(Live::new(&players, &queues));
            listener.players_changed();
        }
        (Err(e), _) | (_, Err(e)) => tracing::warn!("cannot read the players: {e}"),
    }
}
