//! The music page: the start screen, what's opened from there or the sidebar, and search.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use quiet_list::Select;
use serde_json::{Value, json};
use wx_utils::tasks::{sleep, spawn_for};
use wxdragon::prelude::*;

use super::about::About;
use super::choosers::one_of;
use super::commands as id;
use super::group::tab;
use super::home::Home;
use super::list::{List, Look, Row};
use super::pictures;
use super::{App, MUSIC, PLAYERS, QUEUE};
use crate::api::Client;
use crate::i18n::Marked;
use crate::library::{self, Entry, Listing, PAGE, Query, Source};
use crate::model::{Item, MediaType, Player};
use crate::order::Order;
use crate::rows::{Detail, Rows};

/// Rows from the end at which the next page is read.
const AHEAD: usize = 40;
/// How long after the last letter the filter goes to the server, and after the last key a
/// moved track does.
const SETTLE: Duration = Duration::from_millis(500);
/// Letters typed closer together than this look for a row with all of them, as in the list itself.
const TYPING_PAUSE: Duration = Duration::from_secs(1);
/// How long a list or search can take to come before screen readers say it's on its way.
/// Those that come sooner go without saying.
const SLOW: Duration = Duration::from_secs(1);
pub const HOME_TITLE: Marked = mark!("Start");

pub const SEARCH_KINDS: [(Marked, Option<MediaType>); 9] = [
    (mark!("Everything"), None),
    (mark!("Artists"), Some(MediaType::Artist)),
    (mark!("Albums"), Some(MediaType::Album)),
    (mark!("Tracks"), Some(MediaType::Track)),
    (mark!("Playlists"), Some(MediaType::Playlist)),
    (mark!("Radio stations"), Some(MediaType::Radio)),
    (mark!("Podcasts"), Some(MediaType::Podcast)),
    (mark!("Audiobooks"), Some(MediaType::Audiobook)),
    (mark!("Genres"), Some(MediaType::Genre)),
];

/// A list the user has open, or had before going further in.
struct View {
    title: String,
    source: Source,
    query: Query,
    listing: Listing,
    /// Where each letter starts, if it's a long list by name.
    letters: Vec<(char, usize)>,
    /// The row the user was on.
    row: Option<String>,
    /// Whether they were on the rows, rather than on what's over them.
    in_list: bool,
}

impl View {
    /// The start screen, which has its rows by itself.
    fn home() -> Self {
        Self {
            title: HOME_TITLE.text().into(),
            source: Source::Home,
            query: Query::sorted(Order::Own),
            listing: Listing::default(),
            letters: Vec::new(),
            row: None,
            in_list: false,
        }
    }

    /// With the filter, so the user knows why there's less in it.
    fn full_title(&self) -> String {
        match self.query.filter.as_str() {
            "" => self.title.clone(),
            filter => tr!("{title} with \"{filter}\"", title = self.title, filter),
        }
    }

    /// Whether its rows are a playlist's as they are, so that moving one makes sense.
    fn can_reorder(&self) -> bool {
        self.source.editable_playlist().is_some() && self.query == Query::sorted(Order::Own)
    }
}

/// Where the user stays when a list opens.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Open {
    /// Further in; going back returns here.
    Inside,
    /// From the sidebar: going back leads to the start screen.
    Root,
    /// In place of the list that's open; going back skips that one.
    Instead,
    /// The same list again.
    Again,
    /// The same list in another order.
    Sorted,
    /// The same list with other rows left out.
    Filtered,
}

/// Letters typed to find a row that wasn't read yet.
struct Typed {
    text: String,
    at: Instant,
    /// The row their first letter starts at.
    row: usize,
    /// Still being read.
    waiting: bool,
}

/// Where the user was in what's open, while the list says something else is on its way.
struct Loading {
    row: Option<String>,
    in_list: bool,
}

/// A track on its way to another place in its playlist. The rows show it there already.
struct Moving {
    playlist: Item,
    uri: String,
    from: i64,
    to: i64,
    /// The list it was moved in.
    opening: u64,
    sending: bool,
}

pub struct MusicPage {
    pub panel: Panel,
    /// The start screen, there instead of the list until something is opened.
    pub home: Home,
    /// There instead of the list for what has things of several kinds.
    pub shelves: Home,
    /// Over the list, for what has a page of its own.
    pub about: About,
    /// The filter's field, there for the lists that can be filtered.
    filter_row: Panel,
    filter: TextCtrl,
    pub list: List,
    /// Whether the user was on the list last, rather than on what's over it.
    in_list: Cell<bool>,
    rows: Rc<RefCell<Rows>>,
    view: RefCell<Option<View>>,
    history: RefCell<Vec<View>>,
    /// Counts openings, so a slow answer doesn't replace what was opened after it.
    openings: Cell<u64>,
    /// The opening whose answer hasn't come yet.
    waiting: Cell<Option<u64>>,
    /// While the list says that what's being opened is on its way, in place of what's open.
    loading: RefCell<Option<Loading>>,
    loading_more: Cell<bool>,
    typed: RefCell<Option<Typed>>,
    moving: RefCell<Option<Moving>>,
    /// Counts changes to the filter and moves, to act once they stop.
    filter_changes: Cell<u64>,
    moves: Cell<u64>,
}

/// `source` with all the server knows of what it's about, for its page.
async fn whole(client: &Client, source: &Source) -> Source {
    match source {
        Source::Inside(item) if source.about().is_some() => {
            let whole = library::whole(client, item).await;
            Source::Inside(Box::new(whole.unwrap_or_else(|_| (**item).clone())))
        }
        other => other.clone(),
    }
}

/// What the rows of a list look like: a table for tracks, covers for what has them.
fn look(entries: &[Entry]) -> fn(Vec<String>) -> Look {
    let kinds = || entries.iter().map(|e| e.item().map(|i| i.kind));
    let all = |test: fn(MediaType) -> bool| kinds().all(|kind| kind.is_some_and(test));
    let pictured = || {
        entries
            .iter()
            .any(|e| e.item().is_some_and(|i| i.image.is_some()))
    };
    if entries.is_empty() {
        |_| Look::Lines
    } else if !all(|k| !matches!(k, MediaType::Folder | MediaType::Genre)) {
        if pictures::shown() && pictured() {
            Look::Table
        } else {
            |_| Look::Lines
        }
    } else if !pictures::shown()
        || !pictured()
        || all(|k| matches!(k, MediaType::Track | MediaType::PodcastEpisode))
    {
        Look::Table
    } else {
        |_| Look::Covers
    }
}

/// What the rows under what `source` is about are called.
fn rows_title(source: &Source) -> &'static str {
    match source {
        Source::TopTracks(_) => tr!("Top tracks"),
        Source::ArtistTracks(_) => tr!("All tracks"),
        Source::SimilarArtists(_) => tr!("Similar artists"),
        Source::Inside(item) if item.kind == MediaType::Artist => tr!("Albums"),
        Source::Inside(item) if item.kind == MediaType::Podcast => tr!("Episodes"),
        _ => tr!("Tracks"),
    }
}

/// A name for each row that stays with it. The same track can be in a playlist twice.
pub fn keys<'a>(entries: impl IntoIterator<Item = &'a Entry>) -> Vec<String> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    let name = |entry: &Entry| match entry {
        Entry::Item(item) if !item.uri.is_empty() => item.uri.clone(),
        Entry::Item(item) => format!("{}/{}/{}", item.provider, item.item_id, item.name),
        Entry::Link { title, .. } => format!("link {title}"),
    };
    entries
        .into_iter()
        .map(|entry| {
            let name = name(entry);
            let count = seen.entry(name.clone()).or_default();
            *count += 1;
            format!("{name}#{count}")
        })
        .collect()
}

/// Whether a name starts with typed letters, with or without its article.
pub fn starts_with(name: &str, typed: &str) -> bool {
    let name = name.to_lowercase();
    let bare = ["the ", "an ", "a "]
        .iter()
        .find_map(|article| name.strip_prefix(article));
    name.starts_with(typed) || bare.is_some_and(|name| name.starts_with(typed))
}

impl MusicPage {
    pub fn new(parent: &Panel, rows: Rc<RefCell<Rows>>) -> Self {
        let panel = Panel::builder(parent).build();
        let gap = panel.from_dip_int(6);

        // In the order `Tab` goes through them.
        let home = Home::new(&panel, |page| &page.home);
        let shelves = Home::new(&panel, |page| &page.shelves);
        let about = About::new(&panel);
        let filter_row = Panel::builder(&panel).build();
        let fields = BoxSizer::builder(Orientation::Horizontal).build();
        let label = StaticText::builder(&filter_row)
            .with_label(tr!("&Filter:"))
            .build();
        fields.add(
            &label,
            0,
            SizerFlag::AlignCenterVertical | SizerFlag::Right,
            gap,
        );
        let filter = TextCtrl::builder(&filter_row)
            .with_style(TextCtrlStyle::ProcessEnter)
            .build();
        fields.add(&filter, 1, SizerFlag::AlignCenterVertical, 0);
        filter_row.set_sizer(fields, true);
        filter_row.show(false);

        let list = List::new(&panel, HOME_TITLE.text(), true);
        for part in [&shelves.panel, &about.panel, &list.panel] {
            part.show(false);
        }
        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        sizer.add(&home.panel, 1, SizerFlag::Expand, 0);
        sizer.add(&shelves.panel, 1, SizerFlag::Expand, 0);
        sizer.add(&about.panel, 0, SizerFlag::Expand, 0);
        sizer.add(&filter_row, 0, SizerFlag::Expand | SizerFlag::All, gap);
        sizer.add(&list.panel, 1, SizerFlag::Expand, 0);
        panel.set_sizer(sizer, true);
        let page = Self {
            panel,
            home,
            shelves,
            about,
            filter_row,
            filter,
            list,
            in_list: Cell::new(false),
            rows,
            view: RefCell::default(),
            history: RefCell::default(),
            openings: Cell::new(0),
            waiting: Cell::new(None),
            loading: RefCell::new(None),
            loading_more: Cell::new(false),
            typed: RefCell::default(),
            moving: RefCell::default(),
            filter_changes: Cell::new(0),
            moves: Cell::new(0),
        };
        page.reset();
        page
    }

    pub fn bind(app: &Rc<App>) {
        Home::bind(app, |page| &page.home);
        Home::bind(app, |page| &page.shelves);
        About::bind(app);
        let page = &app.music;
        page.list.show_pictures(app);
        let weak = Rc::downgrade(app);
        page.filter.on_text_changed(move |_| {
            if let Some(app) = weak.upgrade() {
                app.filter_soon();
            }
        });
        let weak = Rc::downgrade(app);
        page.filter.on_text_enter(move |_| {
            if let Some(app) = weak.upgrade() {
                app.filter_now();
                app.music.list.set_focus();
            }
        });
        let weak = Rc::downgrade(app);
        page.filter_row.on_char_hook(move |event| {
            let WindowEventData::Keyboard(key) = &event else {
                return;
            };
            let escape = key.get_key_code() == Some(WXK_ESCAPE);
            let Some(app) = weak.upgrade() else { return };
            if escape {
                app.clear_filter();
            }
            event.skip(!escape && !app.page_tab(key));
        });
        let weak = Rc::downgrade(app);
        page.list.on_key_down(move |event| {
            let (Some(app), WindowEventData::Keyboard(key)) = (weak.upgrade(), event) else {
                return false;
            };
            let code = key.get_key_code().unwrap_or(0);
            if app.page_tab(key) {
                return true;
            }
            app.music.in_list.set(true);
            if key.alt_down()
                && !key.control_down()
                && !key.shift_down()
                && matches!(code, WXK_UP | WXK_DOWN)
            {
                app.move_in_playlist(if code == WXK_UP { -1 } else { 1 });
                return true;
            }
            if key.control_down() || key.shift_down() || key.alt_down() {
                return false;
            }
            match code {
                WXK_ESCAPE if app.music.is_filtered() => app.clear_filter(),
                WXK_RETURN | WXK_NUMPAD_ENTER => app.open_or_play(),
                WXK_BACK => app.go_back(),
                WXK_DELETE | WXK_NUMPAD_DELETE => match app.music.entry() {
                    Some(Entry::Item(item))
                        if item.kind == MediaType::Playlist && item.in_library() =>
                    {
                        app.command(id::IN_LIBRARY);
                    }
                    _ => app.command(id::REMOVE_FROM_PLAYLIST),
                },
                _ => {
                    let typed = u32::try_from(code).ok().and_then(char::from_u32);
                    return typed.is_some_and(|c| c.is_ascii_alphanumeric() && app.type_ahead(c));
                }
            }
            true
        });
        let weak = Rc::downgrade(app);
        page.list.on_activate(move || {
            if let Some(app) = weak.upgrade() {
                app.open_or_play();
            }
        });
        let weak = Rc::downgrade(app);
        page.list.on_space(move || {
            if let Some(app) = weak.upgrade() {
                app.command(id::PLAY_PAUSE);
            }
        });
        let weak = Rc::downgrade(app);
        page.list.on_selection_changed(move || {
            if let Some(app) = weak.upgrade() {
                app.load_more();
            }
        });
        let weak = Rc::downgrade(app);
        page.list.on_context_menu(move || {
            let Some(app) = weak.upgrade() else { return };
            let menu = Menu::builder().build();
            match app.music.entry() {
                Some(Entry::Item(item)) => {
                    if item.kind.opens() {
                        menu.append(id::OPEN, &menu!("&Open\tEnter"), "", ItemKind::Normal);
                    }
                    let view = app.music.view.borrow();
                    if let Some(view) = &*view {
                        append_item_commands(
                            &menu,
                            &item,
                            Over::Music(&view.source, view.can_reorder()),
                        );
                    }
                }
                Some(Entry::Link { .. }) => {
                    menu.append(id::OPEN, &menu!("&Open\tEnter"), "", ItemKind::Normal);
                }
                None => return,
            }
            let mut menu = menu;
            app.music.list.popup_menu(&mut menu);
        });
    }

    fn next_opening(&self) -> u64 {
        self.openings.set(self.openings.get() + 1);
        self.typed.take();
        self.openings.get()
    }

    /// The row the user is on.
    pub fn entry(&self) -> Option<Entry> {
        if self.is_loading() {
            return None;
        }
        if self.at_home() {
            return self.home.entry();
        }
        if self.on_shelves() {
            return self.shelves.entry();
        }
        if let Some(item) = self.about.meant().filter(|_| self.has_about()) {
            return Some(Entry::Item(item));
        }
        let index = self.list.selected_index()?;
        self.view
            .borrow()
            .as_ref()?
            .listing
            .entries
            .get(index)
            .cloned()
    }

    fn editable_playlist(&self) -> Option<Item> {
        self.view
            .borrow()
            .as_ref()?
            .source
            .editable_playlist()
            .cloned()
    }

    fn show(&self, view: View, select: Select<String>) {
        self.loading.take();
        let mixed = view.source.mixed();
        let entries = &view.listing.entries;
        let wording = self.rows.borrow();
        let mut columns = wording.columns(entries.iter().filter_map(Entry::item), mixed);
        if matches!(&view.source, Source::Inside(item) if item.kind == MediaType::Album) {
            // The page has said which album it is, and its tracks are known by their numbers.
            columns.retain(|c| !matches!(c, Detail::Album | Detail::Number));
            columns.insert(0, Detail::Number);
        }
        let rows = keys(entries).into_iter().zip(entries).map(|(key, entry)| {
            let label = entry.label(&wording, mixed);
            let cells = match entry.item() {
                Some(item) => wording.cells(item, &columns, mixed),
                None => vec![label.clone()],
            };
            Row {
                key,
                label,
                cells,
                image: entry.item().and_then(|i| i.image.clone()),
            }
        });
        let rows: Vec<_> = rows.collect();
        drop(wording);
        let headings = std::iter::once(tr!("Title")).chain(columns.iter().map(|c| c.heading()));
        let look = look(entries)(headings.map(str::to_owned).collect());
        self.list.set_name(&match view.source.about() {
            Some(_) => rows_title(&view.source).to_owned(),
            None => view.full_title(),
        });
        let filters = view.source.filters();
        if !filters && self.filter.has_focus() {
            self.list.set_focus();
        }
        // Not changed under someone typing in it.
        let other_list = !self.showing(|s| *s == view.source);
        if (other_list || !self.filter.has_focus()) && self.filter.get_value() != view.query.filter
        {
            self.filter.change_value(&view.query.filter);
        }
        self.show_filter(filters);
        self.about.show(&view.source, &view.listing);
        self.view.replace(Some(view));
        self.list.update(look, rows, select);
        self.show_body();
    }

    /// Shows `note` in the list, in place of what's open, until what's called `title` comes.
    fn start_loading(&self, title: &str, note: &str) {
        if self.loading.borrow().is_none() {
            let loading = Loading {
                row: self.place(),
                in_list: self.in_list.get(),
            };
            self.loading.replace(Some(loading));
        }
        self.list.set_name(title);
        self.list.show_note(note);
        self.show_filter(false);
        self.show_body();
    }

    /// Whether the list says something is on its way.
    fn is_loading(&self) -> bool {
        self.loading.borrow().is_some()
    }

    /// Shows what's open again, where the user was, if something else was on its way. Gives
    /// whether it was.
    fn stop_loading(&self) -> bool {
        let Some(loading) = self.loading.take() else {
            return false;
        };
        self.in_list.set(loading.in_list);
        if let Some(view) = self.view.take() {
            self.show(view, loading.row.map_or(Select::Start, Select::Key));
        }
        true
    }

    pub fn at_home(&self) -> bool {
        self.showing(|s| *s == Source::Home)
    }

    fn on_shelves(&self) -> bool {
        (self.view.borrow().as_ref()).is_some_and(|v| v.listing.shelves.is_some())
    }

    /// Whether what's open has a page of its own.
    fn has_about(&self) -> bool {
        self.showing(|s| s.about().is_some())
    }

    /// The row or card the user is on, to come back to.
    fn place(&self) -> Option<String> {
        if self.on_shelves() {
            self.shelves.place()
        } else {
            self.list.selected()
        }
    }

    pub fn can_go_back(&self) -> bool {
        !self.history.borrow().is_empty()
    }

    /// Whether what's open was opened from the sidebar, not from inside something else.
    fn at_root(&self) -> bool {
        self.history.borrow().len() <= 1
    }

    /// Whether the user is on the start screen's lists or the list of what's open.
    fn lists_have_focus(&self) -> bool {
        self.list.has_focus()
            || self.home.has_focus()
            || self.shelves.has_focus()
            || self.about.has_focus()
    }

    pub fn set_focus(&self) {
        if self.is_loading() {
            self.list.set_focus()
        } else if self.at_home() {
            self.home.set_focus()
        } else if self.on_shelves() {
            self.shelves.set_focus()
        } else if self.has_about() && !self.in_list.get() {
            self.about.set_focus()
        } else {
            self.list.set_focus()
        }
    }

    /// Shows the parts of the page that what's open has. The focus moves before what it was on
    /// goes.
    fn show_body(&self) {
        // What's on its way is said in the list.
        let loading = self.is_loading();
        let (home, shelves) = (self.at_home() && !loading, self.on_shelves() && !loading);
        let shown = [
            (&self.home.panel, home),
            (&self.shelves.panel, shelves),
            (&self.about.panel, self.has_about() && !loading),
            (&self.list.panel, !home && !shelves),
        ];
        if shown.iter().all(|(part, on)| part.is_shown() == *on) {
            return;
        }
        let focused = self.lists_have_focus();
        for (part, _) in shown.iter().filter(|(_, on)| *on) {
            part.show(true);
        }
        self.panel.layout();
        if focused {
            self.set_focus();
        }
        for (part, _) in shown.iter().filter(|(_, on)| !on) {
            part.show(false);
        }
        self.panel.layout();
    }

    /// Words the rows anew, after a change in what they say.
    pub fn reword(&self) {
        if let Some(view) = self.view.take() {
            self.show(view, Select::Keep);
        }
    }

    fn show_filter(&self, on: bool) {
        if self.filter_row.is_shown() != on {
            self.filter_row.show(on);
            self.panel.layout();
        }
    }

    fn is_filtered(&self) -> bool {
        self.view
            .borrow()
            .as_ref()
            .is_some_and(|v| !v.query.filter.is_empty())
    }

    /// Whether `test` is true of what the open list shows.
    fn showing(&self, test: impl FnOnce(&Source) -> bool) -> bool {
        self.view.borrow().as_ref().is_some_and(|v| test(&v.source))
    }

    /// Back to the start list, with nothing to go back to.
    pub fn reset(&self) {
        self.next_opening();
        self.history.borrow_mut().clear();
        self.show(View::home(), Select::Start);
    }

    pub fn in_filter(&self) -> bool {
        self.filter.has_focus()
    }
}

/// Which list a context menu is over.
#[derive(Clone, Copy)]
pub enum Over<'a> {
    /// What it shows, and whether its rows can be moved.
    Music(&'a Source, bool),
    Queue,
}

/// What can be done with `item`, as rows of a context menu. Only what applies to it there.
pub fn append_item_commands(menu: &Menu, item: &Item, over: Over) {
    let add = |id, label: &str| {
        menu.append(id, label, "", ItemKind::Normal);
    };
    // The queue has its own ways to play what's in it.
    if matches!(over, Over::Music(..)) && item.playable && item.kind != MediaType::Folder {
        add(id::PLAY, &menu!("&Play\tCtrl+Enter"));
        add(id::PLAY_NEXT, &menu!("Play &next\tCtrl+Shift+Enter"));
        add(id::ADD_TO_QUEUE, &menu!("Add to the &queue\tShift+Enter"));
        if matches!(
            item.kind,
            MediaType::Track | MediaType::Artist | MediaType::Album | MediaType::Playlist
        ) {
            add(id::START_RADIO, tr!("Start a &radio from it"));
        }
        menu.append_separator();
    }
    if item.kind == MediaType::Folder {
        return;
    }
    let favorite = if item.favorite {
        &menu!("Remove from &favorites\tCtrl+D")
    } else {
        &menu!("Add to &favorites\tCtrl+D")
    };
    add(id::FAVORITE, favorite);
    let library = match item.kind {
        _ if !item.in_library() => tr!("Add to the &library"),
        MediaType::Playlist if item.is_own_playlist() => &menu!("&Delete the playlist…\tDelete"),
        MediaType::Playlist => &menu!("Remove from the &library…\tDelete"),
        _ => tr!("Remove from the &library…"),
    };
    add(id::IN_LIBRARY, library);
    if item.is_own_playlist() && item.editable {
        add(id::RENAME, tr!("Rena&me…"));
    }
    if item.is_spoken() {
        add(
            id::MARK_PLAYED,
            if item.fully_played {
                tr!("Mark as unpla&yed")
            } else {
                tr!("Mark as pla&yed")
            },
        );
    }
    if item.kind == MediaType::Track {
        add(id::ADD_TO_PLAYLIST, &menu!("Add to a play&list…\tCtrl+L"));
    }
    if matches!(over, Over::Music(source, _) if source.editable_playlist().is_some()) {
        add(
            id::REMOVE_FROM_PLAYLIST,
            &menu!("Re&move from this playlist\tDelete"),
        );
    }
    if matches!(over, Over::Music(_, true)) {
        add(id::MOVE_UP, &menu!("Move &up\tAlt+Up"));
        add(id::MOVE_DOWN, &menu!("Move do&wn\tAlt+Down"));
    }
    // Not to where the user is already.
    let open = |other: &Item| matches!(over, Over::Music(Source::Inside(here), _) if here.uri == other.uri);
    if item.artists.first().is_some_and(|artist| !open(artist)) {
        add(id::GO_TO_ARTIST, tr!("Go to the &artist"));
    }
    if item.album.as_ref().is_some_and(|album| !open(album)) {
        add(id::GO_TO_ALBUM, tr!("Go to the al&bum"));
    }
    // An artist has its similar ones inside.
    if item.kind == MediaType::Track {
        add(id::SIMILAR, tr!("&Similar tracks"));
    }
}

impl App {
    /// Goes to the start list, wherever the user is.
    pub fn go_home(self: &Rc<Self>) {
        self.show_page(MUSIC);
        self.music.reset();
        self.music.home.forget_place();
        self.focus_list();
        self.show_place();
        self.status(HOME_TITLE.text());
        self.speech.say_after(HOME_TITLE.text());
        self.refresh_home(false);
    }

    /// Brings up the search field.
    pub fn start_search(self: &Rc<Self>) {
        self.sidebar.search.set_focus();
        self.sidebar.search.select_all();
    }

    pub fn search(self: &Rc<Self>) {
        let text = self.sidebar.search.get_value().trim().to_owned();
        if text.is_empty() {
            return;
        }
        let chosen = self.sidebar.kind.get_selection().unwrap_or(0) as usize;
        let kind = SEARCH_KINDS.get(chosen).and_then(|(_, kind)| *kind);
        let title = tr!("Results for {text}", text);
        self.pages.show(MUSIC, || {});
        self.show_place();
        // Going back from the second search leads to where the first one started.
        let again = self.music.showing(|s| matches!(s, Source::Search { .. }));
        self.open(
            Source::Search { text, kind },
            &title,
            if again { Open::Instead } else { Open::Inside },
        );
    }

    /// Opens a place of the sidebar, unless it's what is open.
    pub fn open_root(self: &Rc<Self>, source: Source, title: &str) {
        self.show_place();
        if self.music.at_root() && self.music.showing(|s| *s == source) {
            return;
        }
        if source == Source::Home {
            self.music.reset();
            self.music.home.forget_place();
            self.status(title);
            self.show_place();
            return self.refresh_home(false);
        }
        self.open(source, title, Open::Root);
    }

    fn fill_shelves(self: &Rc<Self>, view: &View) {
        if let Some(shelves) = &view.listing.shelves {
            self.music.shelves.fill(0, shelves.clone(), self);
            self.music.shelves.say_empty(tr!("Nothing here"));
        }
    }

    /// `Tab` through the page: what it's about, an artist's tabs, the filter and the rows are one
    /// stop each. Gives whether `key` was it.
    pub fn page_tab(self: &Rc<Self>, key: &wxdragon::event::KeyboardEvent) -> bool {
        let Some(forward) = tab(key) else {
            return false;
        };
        let page = &self.music;
        let about = page.has_about() && !page.is_loading();
        type Stop<'a> = (bool, bool, Box<dyn Fn() + 'a>);
        let stops: [Stop; 4] = [
            (
                about,
                page.about.has_focus() && !page.about.on_tabs(),
                Box::new(|| page.about.set_focus()),
            ),
            (
                about && page.about.has_tabs(),
                page.about.on_tabs(),
                Box::new(|| page.about.focus_tabs()),
            ),
            (
                page.filter_row.is_shown(),
                page.in_filter(),
                Box::new(|| page.filter.set_focus()),
            ),
            (
                true,
                page.list.has_focus(),
                Box::new(|| page.list.set_focus()),
            ),
        ];
        let stops: Vec<_> = stops.iter().filter(|(there, ..)| *there).collect();
        let at = stops.iter().position(|(_, here, _)| *here).unwrap_or(0);
        let to = at.checked_add_signed(if forward { 1 } else { -1 });
        match to.and_then(|to| Some((to, stops.get(to)?))) {
            Some((to, (.., go))) => {
                page.in_list.set(to + 1 == stops.len());
                go();
            }
            None => self.leave_page(forward),
        }
        true
    }

    /// Brings the sidebar and the toolbar in line with what's open.
    pub fn show_place(&self) {
        // Not under a user who may have gone on in it already.
        if let Some(view) = &*self.music.view.borrow()
            && !self.sidebar.on_tree()
        {
            self.sidebar.select(&view.source);
        }
        let page = self.pages.open();
        self.toolbar
            .enable_tool(id::BACK, page != MUSIC || self.music.can_go_back());
        for (tool, its) in [(id::PAGE_QUEUE, QUEUE), (id::PAGE_PLAYERS, PLAYERS)] {
            self.toolbar.toggle_tool(tool, page == its);
        }
    }

    pub fn open(self: &Rc<Self>, source: Source, title: &str, how: Open) {
        let query = self.query_of(&source);
        self.open_in(source, query, title, how);
    }

    /// How lists like `source` come unless the user asks for something else.
    fn query_of(&self, source: &Source) -> Query {
        let hide_played = self.config.borrow().hide_played && source.has_episodes();
        Query {
            hide_played,
            ..Query::sorted(self.order_of(source))
        }
    }

    /// The order the user chose for lists like `source`, or the usual one.
    fn order_of(&self, source: &Source) -> Order {
        let orders = source.orders();
        let config = self.config.borrow();
        let chosen = source
            .order_key()
            .and_then(|key| Order::from_id(config.orders.get(&key)?));
        chosen
            .filter(|o| orders.contains(o))
            .or_else(|| orders.first().copied())
            .unwrap_or(Order::Own)
    }

    fn open_in(self: &Rc<Self>, source: Source, query: Query, title: &str, how: Open) {
        let Some(client) = self.client() else {
            return self.fail(tr!("Not connected"));
        };
        let page = &self.music;
        let opening = page.next_opening();
        page.waiting.set(Some(opening));
        self.status(&tr!("Loading {title}…", title));
        let (note, slow) = match &source {
            Source::Search { text, .. } => (tr!("Searching…"), tr!("Searching for {text}…", text)),
            _ => (tr!("Loading…"), tr!("Loading {title}…", title)),
        };
        // Something else takes the list's place, unless it's more of the page that's open.
        let further = matches!(how, Open::Inside | Open::Root | Open::Instead);
        let stays = page.has_about() && source.about().is_some_and(|i| page.about.is_about(i));
        if further && !stays {
            page.start_loading(title, note);
        }
        // Not while the user types in the filter, whose rows are said when they come.
        if how != Open::Filtered {
            self.say_if_slow(opening, slow);
        }
        let title = title.to_owned();
        let work = async move {
            let listing = library::list(&client, &source, &query, 0, PAGE);
            let (listing, source) = futures_util::join!(listing, whole(&client, &source));
            (source, query, listing)
        };
        self.work(work, move |app, (source, query, listing)| {
            let page = &app.music;
            if page.openings.get() != opening {
                return;
            }
            page.waiting.set(None);
            let listing = match listing {
                Ok(listing) => listing,
                Err(e) => {
                    page.stop_loading();
                    return app.fail(&tr!("Cannot open {title}: {e}", title, e));
                }
            };
            let select = match how {
                Open::Again => Select::Keep,
                Open::Inside | Open::Root | Open::Instead | Open::Sorted | Open::Filtered => {
                    Select::Start
                }
            };
            // Where the user was before the list said this was on its way.
            let (row, in_list) = match page.loading.take() {
                Some(loading) => (loading.row, loading.in_list),
                None => (page.place(), page.in_list.get()),
            };
            let further = matches!(how, Open::Inside | Open::Root | Open::Instead);
            let stays = !further || source.about().is_some_and(|i| page.about.is_about(i));
            let focused = page.lists_have_focus();
            if let (Open::Inside, Some(view)) = (how, page.view.take()) {
                let view = View {
                    row,
                    in_list,
                    ..view
                };
                page.history.borrow_mut().push(view);
            }
            if how == Open::Root {
                page.history.replace(vec![View::home()]);
            }
            let count = listing.count();
            let long = listing.next.is_some();
            let view = View {
                title,
                source,
                query,
                listing,
                letters: Vec::new(),
                row: None,
                in_list: false,
            };
            let title = view.full_title();
            let summary = match count {
                0 => tr!("{title}: nothing here", title),
                n if long => tr!("{title}: {n} or more items", title, n),
                n => trn!(n, "{title}: {n} item", "{title}: {n} items", title),
            };
            // The usual order goes without saying, unless it was just asked for.
            let usual = view
                .source
                .orders()
                .first()
                .is_none_or(|usual| *usual == view.query.order);
            let summary = if count > 1 && (!usual || how == Open::Sorted) {
                format!("{summary}, {}", view.query.order.sorted())
            } else {
                summary
            };
            if !stays {
                page.in_list.set(false);
                page.shelves.set_place(None);
            }
            app.fill_shelves(&view);
            page.show(view, select);
            if focused && !stays {
                page.set_focus();
            }
            app.load_about_picture();
            app.show_place();
            if long {
                app.read_letters();
            }
            let searched = page.showing(|s| matches!(s, Source::Search { .. }));
            if count > 0 && searched && app.sidebar.search.has_focus() {
                // Found something, so on to it. Otherwise the user can change what they typed.
                page.set_focus();
            }
            app.status(&summary);
            // The row the user lands on is read by itself; the title says what list it's in.
            // What has a page says its name as the user gets to its buttons.
            let unsaid = page.lists_have_focus() && how != Open::Again && !page.has_about();
            if unsaid || count == 0 || how == Open::Filtered {
                app.speech.say_after(&summary);
            }
        });
    }

    /// Says `text` if opening `opening` is still on its way after a moment.
    fn say_if_slow(self: &Rc<Self>, opening: u64, text: String) {
        let weak = Rc::downgrade(self);
        spawn_for(&self.frame, async move {
            sleep(SLOW).await;
            let Some(app) = weak.upgrade() else { return };
            let page = &app.music;
            if page.openings.get() == opening && page.waiting.get() == Some(opening) {
                app.speech.say_after(&text);
            }
        });
    }

    /// Reads the next page once the user nears the end of the list.
    pub fn load_more(self: &Rc<Self>) {
        let page = &self.music;
        if page
            .list
            .selected_index()
            .is_some_and(|i| i + AHEAD >= page.list.len())
        {
            self.load_until(0);
        }
    }

    /// Reads on, a page or as far as row `row` and a page after it.
    fn load_until(self: &Rc<Self>, row: usize) {
        let page = &self.music;
        let next = page
            .view
            .borrow()
            .as_ref()
            .and_then(|v| Some((v.source.clone(), v.query.clone(), v.listing.next?)));
        // Not of what's open while something else is on its way.
        let busy = page.loading_more.get() || page.is_loading();
        let (false, Some((source, query, offset)), Some(client)) = (busy, next, self.client())
        else {
            return;
        };
        page.loading_more.set(true);
        let opening = page.openings.get();
        let limit = PAGE.max((row + PAGE).saturating_sub(offset));
        let work = async move { library::list(&client, &source, &query, offset, limit).await };
        self.work(work, move |app, listing| {
            let page = &app.music;
            page.loading_more.set(false);
            if page.openings.get() != opening {
                return;
            }
            let listing = match listing {
                Ok(listing) => listing,
                Err(e) => {
                    page.typed.take();
                    return app.fail(&tr!("Cannot read more: {e}", e));
                }
            };
            let Some(mut view) = page.view.take() else {
                return;
            };
            view.listing.entries.extend(listing.entries);
            view.listing.next = listing.next;
            page.show(view, Select::Keep);
            if page.typed.borrow().as_ref().is_some_and(|t| t.waiting) {
                app.find_typed();
            }
        });
    }

    /// Asks where the letters start in the long list that's open.
    fn read_letters(self: &Rc<Self>) {
        let opening = self.music.openings.get();
        let view = self
            .music
            .view
            .borrow()
            .as_ref()
            .map(|v| (v.source.clone(), v.query.clone()));
        let (Some((source, query)), Some(client)) = (view, self.client()) else {
            return;
        };
        self.work(
            async move { library::letters(&client, &source, &query).await },
            move |app, letters| {
                if app.music.openings.get() == opening
                    && let Some(view) = &mut *app.music.view.borrow_mut()
                {
                    view.letters = letters;
                }
            },
        );
    }

    /// Takes a letter typed in the list if it leads to rows that weren't read yet. The list
    /// finds the others by itself.
    fn type_ahead(self: &Rc<Self>, letter: char) -> bool {
        let page = &self.music;
        if page.is_loading() {
            return false;
        }
        let letter = letter.to_ascii_lowercase();
        let going_on = page.typed.borrow_mut().as_mut().is_some_and(|typed| {
            let going_on = typed.at.elapsed() <= TYPING_PAUSE || typed.waiting;
            if going_on {
                typed.text.push(letter);
                typed.at = Instant::now();
            }
            going_on
        });
        if !going_on {
            page.typed.take();
            let start = if letter.is_ascii_alphabetic() {
                letter.to_ascii_uppercase()
            } else {
                '#'
            };
            let row = page.view.borrow().as_ref().and_then(|v| {
                let row = v.letters.iter().find(|(l, _)| *l == start)?.1;
                (row >= v.listing.next?).then_some(row)
            });
            let Some(row) = row else { return false };
            page.typed.replace(Some(Typed {
                text: letter.into(),
                at: Instant::now(),
                row,
                waiting: true,
            }));
            self.status(tr!("Loading…"));
        }
        self.find_typed();
        true
    }

    /// Goes to the row that was typed for, reading up to it first.
    fn find_typed(self: &Rc<Self>) {
        let page = &self.music;
        let Some((text, row)) = page
            .typed
            .borrow()
            .as_ref()
            .map(|t| (t.text.clone(), t.row))
        else {
            return;
        };
        let found = page.view.borrow().as_ref().map(|view| {
            let entries = &view.listing.entries;
            if row >= entries.len() && view.listing.next.is_some() {
                return None;
            }
            let matches = |e: &Entry| e.item().is_some_and(|i| starts_with(&i.name, &text));
            let start = row.min(entries.len());
            let found = entries[start..].iter().position(matches).map(|i| start + i);
            // The first letter's rows may be there under another one: "The Beatles" for B.
            found
                .or((text.len() == 1).then_some(start))
                .and_then(|i| keys(entries).into_iter().nth(i))
                .or_else(|| {
                    // Nothing has all the letters, so the user stays.
                    page.list.selected()
                })
        });
        match found {
            None => {}
            Some(None) if !page.loading_more.get() => self.load_until(row),
            Some(None) => {}
            Some(Some(key)) => {
                let title = page.view.borrow().as_ref().map(View::full_title);
                self.status(&title.unwrap_or_default());
                if let Some(typed) = &mut *page.typed.borrow_mut() {
                    typed.waiting = false;
                }
                page.list.select(&key);
            }
        }
    }

    /// Goes to the filter's field, for the lists that have one.
    pub fn start_filter(self: &Rc<Self>) {
        self.show_page(MUSIC);
        if !self.music.showing(Source::filters) {
            return self.fail(tr!("This list can't be filtered"));
        }
        self.music.filter.set_focus();
        self.music.filter.select_all();
    }

    fn filter_soon(self: &Rc<Self>) {
        let this = self.music.filter_changes.get() + 1;
        self.music.filter_changes.set(this);
        let weak = Rc::downgrade(self);
        spawn_for(&self.frame, async move {
            sleep(SETTLE).await;
            if let Some(app) = weak
                .upgrade()
                .filter(|app| app.music.filter_changes.get() == this)
            {
                app.filter_now();
            }
        });
    }

    /// Reads the open list again if the filter's field says something else than before.
    fn filter_now(self: &Rc<Self>) {
        self.music
            .filter_changes
            .set(self.music.filter_changes.get() + 1);
        let filter = self.music.filter.get_value().trim().to_owned();
        let view = self
            .music
            .view
            .borrow()
            .as_ref()
            .map(|v| (v.source.clone(), v.query.clone(), v.title.clone()));
        if let Some((source, query, title)) =
            view.filter(|(source, query, _)| source.filters() && query.filter != filter)
        {
            self.open_in(source, Query { filter, ..query }, &title, Open::Filtered);
        } else if self.music.in_filter() {
            // Back to what it was before the last letters were answered.
            self.music.next_opening();
        }
    }

    /// Escape: all the rows again.
    fn clear_filter(self: &Rc<Self>) {
        self.music.filter.change_value("");
        self.music.list.set_focus();
        // Also when an answer to the last letters is still on its way.
        self.music.next_opening();
        self.filter_now();
    }

    pub fn toggle_hide_played(self: &Rc<Self>) {
        let hide = {
            let mut config = self.config.borrow_mut();
            config.hide_played = !config.hide_played;
            config.hide_played
        };
        self.save();
        self.refresh_menu();
        self.report(if hide {
            tr!("Played episodes are hidden")
        } else {
            tr!("Played episodes are shown")
        });
        if self.music.showing(Source::has_episodes) {
            self.refresh_music();
        }
    }

    pub fn go_back(self: &Rc<Self>) {
        let page = &self.music;
        // Back to what was open, from what was on its way.
        if page.stop_loading() {
            page.next_opening();
            page.waiting.set(None);
            let title = (page.view.borrow().as_ref()).map_or_else(String::new, View::full_title);
            self.show_place();
            self.status(&title);
            self.speech.say_after(&title);
            return;
        }
        let Some(mut view) = page.history.borrow_mut().pop() else {
            self.speech.say(tr!("This is the start"));
            return;
        };
        page.next_opening();
        let select = view.row.take().map_or(Select::Start, Select::Key);
        let title = view.title.clone();
        let focused = page.lists_have_focus();
        page.in_list.set(view.in_list);
        if let (Select::Key(key), true) = (&select, view.listing.shelves.is_some()) {
            page.shelves.set_place(Some(key.clone()));
        }
        self.fill_shelves(&view);
        page.show(view, select);
        if focused {
            page.set_focus();
        }
        self.load_about_picture();
        if let Some(view) = &*page.view.borrow() {
            self.sidebar.select(&view.source);
        }
        self.show_place();
        self.status(&title);
        if !page.has_about() || page.in_list.get() {
            self.speech.say_after(&title);
        }
        if page.at_home() {
            self.refresh_home(false);
        }
    }

    pub fn refresh_music(self: &Rc<Self>) {
        if self.music.at_home() {
            return self.refresh_home(true);
        }
        let view = self
            .music
            .view
            .borrow()
            .as_ref()
            .map(|v| (v.source.clone(), v.query.clone(), v.title.clone()));
        if let Some((source, mut query, title)) = view {
            query.hide_played = self.query_of(&source).hide_played;
            self.open_in(source, query, &title, Open::Again);
        }
    }

    /// Asks what order the open list should have, and remembers it for lists like it.
    pub fn sort_music(self: &Rc<Self>) {
        let view = self
            .music
            .view
            .borrow()
            .as_ref()
            .map(|v| (v.source.clone(), v.query.clone(), v.title.clone()));
        let orders = view
            .as_ref()
            .map_or(&[][..], |(source, ..)| source.orders());
        let Some((source, query, title)) =
            view.filter(|_| self.pages.open() == MUSIC && !orders.is_empty())
        else {
            return self.fail(tr!("This list can't be sorted"));
        };
        let rows: Vec<_> = orders.iter().map(|o| o.label().to_owned()).collect();
        let now = orders.iter().position(|o| *o == query.order).unwrap_or(0);
        let Some(chosen) = one_of(
            &self.frame,
            &tr!("Sort {title}", title),
            tr!("Sort &by:"),
            tr!("&Sort"),
            &rows,
            now,
        ) else {
            return;
        };
        let chosen = orders[chosen];
        if chosen == query.order {
            return;
        }
        if let Some(key) = source.order_key() {
            let mut config = self.config.borrow_mut();
            if chosen == orders[0] {
                config.orders.remove(&key);
            } else {
                config.orders.insert(key, chosen.id().to_owned());
            }
            drop(config);
            self.save();
        }
        self.open_in(
            source,
            Query {
                order: chosen,
                ..query
            },
            &title,
            Open::Sorted,
        );
    }

    /// Enter: goes into what has something inside, and plays the rest.
    pub fn open_or_play(self: &Rc<Self>) {
        match self.music.entry() {
            Some(Entry::Link { title, source }) => self.open(source, &title, Open::Inside),
            Some(Entry::Item(item)) if item.kind == MediaType::Folder => {
                self.open(Source::Browse(item.path.clone()), &item.name, Open::Inside);
            }
            Some(Entry::Item(item)) if item.kind.opens() => self.open_item(&item),
            Some(Entry::Item(item)) => {
                // A track in an album or playlist goes on with the ones after it.
                let whole = self.music.view.borrow().as_ref().and_then(|v| {
                    let mut args = json!({ "start_item": item.item_id });
                    // In the order the user sees.
                    v.query.order.ask(&v.source, &mut args);
                    Some((v.source.plays_on()?.clone(), args))
                });
                match whole {
                    Some((whole, args)) => self.play_media(&whole, None, args, &item.name),
                    None => self.play_media(&item, None, Value::Null, &item.name),
                }
            }
            None => {}
        }
    }

    pub fn open_item(self: &Rc<Self>, item: &Item) {
        self.show_page(MUSIC);
        self.open(
            Source::Inside(Box::new(item.clone())),
            &item.title(),
            Open::Inside,
        );
    }

    /// The item a command is about: the row the user is on, in the page that's open.
    pub fn item_meant(&self) -> Option<Item> {
        match self.pages.open() {
            MUSIC => self.music.entry().and_then(|e| e.item().cloned()),
            QUEUE => self.queue.selected().and_then(|i| i.media),
            _ => None,
        }
        .filter(|i| i.kind != MediaType::Folder)
    }

    /// Plays `item` on the selected player. Without an `option`, the server does with the
    /// queue what the user has set there for that kind of item.
    pub fn play_media(self: &Rc<Self>, item: &Item, option: Option<&str>, more: Value, name: &str) {
        let Some(player) = self.selected() else {
            return self.fail(tr!("No player to play it on"));
        };
        let queue = {
            let live = self.live.borrow();
            live.queue_of(&player)
                .map_or_else(|| live.leader(&player).id.clone(), |q| q.id.clone())
        };
        let mut args = json!({ "queue_id": queue, "media": item.uri });
        if let Some(option) = option {
            args["option"] = option.into();
        }
        if let (Some(args), Value::Object(more)) = (args.as_object_mut(), more) {
            args.extend(more);
        }
        self.send("player_queues/play_media", args, tr!("Cannot play it"));
        self.report(&match option {
            Some("next") => tr!("{name} plays next", name),
            Some("add") => tr!("{name} added to the queue", name),
            _ => tr!("Playing {name} on {player}", name, player = player.name),
        });
    }

    pub fn play_item(self: &Rc<Self>, option: Option<&str>, more: Value) {
        match self.item_meant() {
            Some(item) if item.playable => self.play_media(&item, option, more, &item.name),
            Some(_) => self.fail(tr!("It can't be played")),
            None => self.fail(tr!("Choose something to play first")),
        }
    }

    pub fn toggle_favorite(self: &Rc<Self>) {
        let Some(item) = self.item_meant() else {
            return self.fail(tr!("Choose an item first"));
        };
        let favorite = !item.favorite;
        let done = if favorite {
            tr!("Added to favorites")
        } else {
            tr!("Removed from favorites")
        };
        self.change(
            "music/favorites/set_item",
            json!({ "item": item.uri, "favorite": favorite }),
            done,
        );
    }

    /// Adds what `player` plays to the favorites. The server knows the song on many radio
    /// stations, but finds it by name, so the answer says which one it took.
    pub fn favorite_playing(self: &Rc<Self>, player: &Player) {
        let (playing, song) = {
            let live = self.live.borrow();
            let leader = live.leader(player);
            // Without an artist it's the name of the station.
            let song = leader.artist.as_ref().and_then(|_| leader.now_playing());
            (live.queue_of(player).and_then(|q| q.current.clone()), song)
        };
        self.ask(
            "players/currently_playing_track",
            json!({ "player_id": player.id }),
            move |app, answer| {
                let item = match answer {
                    Ok(track) => Item::parse(&track)
                        .or_else(|| playing.clone().filter(|i| i.kind != MediaType::Radio)),
                    Err(e) => return app.fail(&tr!("Cannot read what's playing: {e}", e)),
                };
                let Some(item) = item else {
                    return app.fail(&match (playing, song) {
                        (None, _) => tr!("Nothing playing").into(),
                        (_, Some(song)) => tr!("Cannot find {song} in your music services", song),
                        _ => tr!("The station doesn't say which song is playing").into(),
                    });
                };
                let name = match item.artists.first() {
                    Some(artist) => tr!(
                        "{title} by {artist}",
                        title = item.title(),
                        artist = artist.name
                    ),
                    None => item.title(),
                };
                if item.favorite {
                    return app.report(&tr!("Already a favorite: {name}", name));
                }
                app.ask(
                    "music/favorites/set_item",
                    json!({ "item": item.uri, "favorite": true }),
                    move |app, answer| match answer {
                        Ok(_) => app.report(&tr!("Added to favorites: {name}", name)),
                        Err(e) => app.fail(&tr!("Cannot add it to favorites: {e}", e)),
                    },
                );
            },
        );
    }

    pub fn toggle_library(self: &Rc<Self>) {
        let Some(item) = self.item_meant() else {
            return self.fail(tr!("Choose an item first"));
        };
        if !item.in_library() {
            return self.change(
                "music/library/add_item",
                json!({ "item": item.uri }),
                tr!("Added to the library"),
            );
        }
        let own = item.is_own_playlist();
        let question = if own {
            tr!(
                "Delete the playlist \"{name}\"? This can't be undone.",
                name = item.name
            )
        } else {
            tr!("Remove \"{name}\" from your library?", name = item.name)
        };
        if self.confirm(question, crate::APP_NAME) {
            let args = json!({ "media_type": item.kind.id(), "library_item_id": item.item_id });
            self.change(
                "music/library/remove_item",
                args,
                if own {
                    tr!("Deleted")
                } else {
                    tr!("Removed from the library")
                },
            );
        }
    }

    /// Changes something in the library, says `done`, and reads the open list again.
    fn change(self: &Rc<Self>, command: &'static str, args: Value, done: &'static str) {
        self.ask(command, args, move |app, answer| match answer {
            Ok(_) => {
                app.report(done);
                app.refresh_music();
            }
            Err(e) => app.fail(&tr!("It didn't work: {e}", e)),
        });
    }

    pub fn add_to_playlist(self: &Rc<Self>) {
        let Some(item) = self.item_meant() else {
            return self.fail(tr!("Choose a track first"));
        };
        if item.kind != MediaType::Track {
            return self.fail(tr!("Only tracks can be added to playlists"));
        }
        self.ask(
            "music/playlists/library_items",
            json!({ "limit": 1000 }),
            move |app, answer| {
                let playlists = match answer {
                    Ok(list) => Item::parse_list(&list)
                        .into_iter()
                        .filter(|p| p.editable)
                        .collect::<Vec<_>>(),
                    Err(e) => return app.fail(&tr!("Cannot read your playlists: {e}", e)),
                };
                let mut rows = vec![tr!("New playlist…").to_owned()];
                rows.extend(playlists.iter().map(Item::title));
                let title = tr!("Add {name} to a playlist", name = item.name);
                let Some(chosen) =
                    one_of(&app.frame, &title, tr!("&Playlist:"), tr!("&Add"), &rows, 0)
                else {
                    return;
                };
                let add = move |app: &Rc<Self>, playlist: &Item| {
                    let args = json!({ "db_playlist_id": playlist.item_id, "uris": [item.uri] });
                    app.change(
                        "music/playlists/add_playlist_tracks",
                        args,
                        tr!("Added to the playlist"),
                    );
                };
                if chosen > 0 {
                    return add(app, &playlists[chosen - 1]);
                }
                let Some(name) =
                    wx_utils::prompt_text(&app.frame, tr!("Playlist name:"), tr!("New playlist"))
                else {
                    return;
                };
                app.ask(
                    "music/playlists/create_playlist",
                    json!({ "name": name }),
                    move |app, answer| match answer.map(|p| Item::parse(&p)) {
                        Ok(Some(playlist)) => add(app, &playlist),
                        Ok(None) => app.fail(tr!("Cannot make the playlist")),
                        Err(e) => app.fail(&tr!("Cannot make the playlist: {e}", e)),
                    },
                );
            },
        );
    }

    pub fn remove_from_playlist(self: &Rc<Self>) {
        let (Some(playlist), Some(item)) = (self.music.editable_playlist(), self.item_meant())
        else {
            return self.fail(tr!("Open one of your playlists and choose a track first"));
        };
        if self.music.moving.borrow().is_some() {
            return self.fail(tr!("The last move isn't done yet"));
        }
        let Some(position) = item.position else {
            return self.fail(tr!("Its place in the playlist is not known"));
        };
        let question = tr!(
            "Remove \"{name}\" from \"{playlist}\"?",
            name = item.name,
            playlist = playlist.name
        );
        if self.confirm(question, crate::APP_NAME) {
            let args = json!({ "db_playlist_id": playlist.item_id, "positions_to_remove": [position], "uris": [item.uri] });
            self.change(
                "music/playlists/remove_playlist_tracks",
                args,
                tr!("Removed from the playlist"),
            );
        }
    }

    /// Moves the track the user is on up or down in its playlist.
    pub fn move_in_playlist(self: &Rc<Self>, by: isize) {
        let page = &self.music;
        let can = page
            .view
            .borrow()
            .as_ref()
            .map(|v| (v.source.editable_playlist().cloned(), v.can_reorder()));
        let playlist = match can {
            Some((Some(playlist), true)) if self.pages.open() == MUSIC => playlist,
            Some((Some(_), false)) => {
                return self.fail(tr!(
                    "Tracks can only be moved in the playlist's own order, with no filter"
                ));
            }
            _ => return self.fail(tr!("Tracks can only be moved in your own playlists")),
        };
        let Some(index) = page.list.selected_index() else {
            return;
        };
        let Some(Entry::Item(item)) = page.entry() else {
            return;
        };
        if page
            .moving
            .borrow()
            .as_ref()
            .is_some_and(|m| m.uri != item.uri || Some(m.to) != item.position)
        {
            return self.fail(tr!("The last move isn't done yet"));
        }
        // Shown right away: some music services take seconds.
        let moved = {
            let mut view = page.view.borrow_mut();
            let entries = view.as_mut().map(|v| &mut v.listing.entries);
            entries.and_then(|entries| {
                let to = index
                    .checked_add_signed(by)
                    .filter(|to| *to < entries.len())?;
                let places = [index, to].map(|i| entries[i].item().and_then(|i| i.position));
                let (Some(from_place), Some(to_place)) = (places[0], places[1]) else {
                    return None;
                };
                entries.swap(index, to);
                for (i, place) in [(index, from_place), (to, to_place)] {
                    if let Entry::Item(item) = &mut entries[i] {
                        item.position = Some(place);
                    }
                }
                Some((from_place, to_place))
            })
        };
        let Some((from, to)) = moved else {
            return self.cannot_move();
        };
        page.reword();
        self.speech.say(&tr!("Moved to {place}", place = to));
        let opening = page.openings.get();
        let mut moving = page.moving.borrow_mut();
        match &mut *moving {
            Some(moving) => moving.to = to,
            None => {
                *moving = Some(Moving {
                    playlist,
                    uri: item.uri,
                    from,
                    to,
                    opening,
                    sending: false,
                })
            }
        }
        drop(moving);
        let this = page.moves.get() + 1;
        page.moves.set(this);
        let weak = Rc::downgrade(self);
        spawn_for(&self.frame, async move {
            sleep(SETTLE).await;
            if let Some(app) = weak.upgrade().filter(|app| app.music.moves.get() == this) {
                app.send_move();
            }
        });
    }

    /// Tells the server where the track went. It takes one move at a time.
    fn send_move(self: &Rc<Self>) {
        let mut moving = self.music.moving.borrow_mut();
        let Some(now) = moving.as_mut().filter(|m| !m.sending) else {
            return;
        };
        if now.from == now.to {
            *moving = None;
            return;
        }
        now.sending = true;
        let to = now.to;
        let args = json!({
            "db_playlist_id": now.playlist.item_id, "positions": [now.from], "to_position": to, "uris": [now.uri],
        });
        drop(moving);
        let Some(client) = self.client() else {
            self.music.moving.take();
            return self.fail(tr!("Not connected"));
        };
        let work = async move {
            client
                .call("music/playlists/move_playlist_tracks", args)
                .await
        };
        self.work(work, move |app, answer| {
            let mut moving = app.music.moving.borrow_mut();
            let Some(now) = moving.as_mut() else { return };
            if answer.is_ok() && now.to != to {
                // It went on meanwhile.
                (now.from, now.sending) = (to, false);
                drop(moving);
                return app.send_move();
            }
            let done = moving.take();
            drop(moving);
            // What was read in between may have it at its old place.
            let stale = done.is_some_and(|m| {
                m.opening != app.music.openings.get()
                    && app.music.showing(|s| {
                        s.editable_playlist()
                            .is_some_and(|p| p.uri == m.playlist.uri)
                    })
            });
            if let Err(e) = &answer {
                app.fail(&tr!("Cannot move it: {e}", e));
            }
            if stale || answer.is_err() {
                app.refresh_music();
            }
        });
    }

    pub fn rename_playlist(self: &Rc<Self>) {
        let Some(item) = self
            .item_meant()
            .filter(|i| i.is_own_playlist() && i.editable)
        else {
            return self.fail(tr!("Only playlists made in Music Assistant can be renamed"));
        };
        let dialog = TextEntryDialog::builder(
            &self.frame,
            tr!("Playlist name:"),
            tr!("Rename the playlist"),
        )
        .with_default_value(&item.name)
        .with_style(TextEntryDialogStyle::Default | TextEntryDialogStyle::ProcessEnter)
        .build();
        let accepted = dialog.show_modal() == ID_OK;
        let name = dialog.get_value().unwrap_or_default().trim().to_owned();
        dialog.destroy();
        if !accepted || name.is_empty() || name == item.name {
            return;
        }
        // Reading it would also have the server refresh its metadata, which puts the old name back.
        let args = json!({
            "item_id": item.item_id, "provider_instance_id_or_domain": item.provider, "allow_update_metadata": false,
        });
        // The server takes the whole playlist, so with everything else as it is.
        self.ask(
            "music/playlists/get",
            args,
            move |app, answer| match answer {
                Ok(mut playlist) if playlist.is_object() => {
                    playlist["name"] = name.into();
                    playlist["sort_name"] = Value::Null;
                    let args =
                        json!({ "item_id": item.item_id, "update": playlist, "overwrite": true });
                    app.change("music/playlists/update", args, tr!("Renamed"));
                }
                Ok(_) => app.fail(tr!("The playlist is not there any more")),
                Err(e) => app.fail(&tr!("Cannot rename it: {e}", e)),
            },
        );
    }

    pub fn toggle_played(self: &Rc<Self>) {
        let Some(item) = self.item_meant().filter(Item::is_spoken) else {
            return self.fail(tr!(
                "Only podcast episodes and audiobooks can be marked as played"
            ));
        };
        let media = json!({
            "item_id": item.item_id, "provider": item.provider, "media_type": item.kind.id(), "name": item.name,
        });
        let (command, done) = if item.fully_played {
            ("music/mark_unplayed", tr!("Marked as unplayed"))
        } else {
            ("music/mark_played", tr!("Marked as played"))
        };
        self.change(command, json!({ "media_item": media }), done);
    }

    pub fn go_to_artist(self: &Rc<Self>) {
        match self.item_meant().and_then(|i| i.artists.first().cloned()) {
            Some(artist) => self.open_item(&Item {
                kind: MediaType::Artist,
                ..artist
            }),
            None => self.fail(tr!("It has no artist")),
        }
    }

    pub fn go_to_album(self: &Rc<Self>) {
        match self.item_meant().and_then(|i| i.album) {
            Some(album) => self.open_item(&Item {
                kind: MediaType::Album,
                ..*album
            }),
            None => self.fail(tr!("It has no album")),
        }
    }

    pub fn show_similar(self: &Rc<Self>) {
        let Some(item) = self.item_meant().filter(|i| i.kind == MediaType::Track) else {
            return self.fail(tr!("Choose a track first"));
        };
        let title = tr!("Similar to {name}", name = item.name);
        let source = Source::SimilarTracks(Box::new(item));
        self.show_page(MUSIC);
        self.open(source, &title, Open::Inside);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_finds_names_without_their_article() {
        assert!(starts_with("The Beatles", "bea") && starts_with("The Beatles", "the b"));
        assert!(!starts_with("Abba", "b"));
    }

    #[test]
    fn a_track_twice_in_a_playlist_is_two_rows() {
        let track =
            |uri: &str| Entry::Item(Item::parse(&json!({ "name": "T", "uri": uri })).unwrap());
        let keys = keys(&[track("a"), track("b"), track("a")]);
        assert_eq!(keys, ["a#1", "b#1", "a#2"]);
    }
}
