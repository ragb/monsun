//! The music page: places to browse, search, and the list of what's there.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use quiet_list::{QuietList, Select};
use serde_json::{Value, json};
use wx_utils::tasks::{sleep, spawn_for};
use wxdragon::prelude::*;

use super::App;
use super::choosers::one_of;
use super::commands as id;
use crate::library::{self, Entry, Listing, Source};
use crate::model::{Item, MediaType};

/// Rows from the end at which the next page is read.
const AHEAD: usize = 40;
/// How long the selection rests on a place before it opens, so arrowing past doesn't.
const REST: Duration = Duration::from_millis(350);

fn places() -> Vec<(&'static str, Source)> {
    let library = |kind| Source::Library { kind, favorites: false };
    vec![
        ("Discover", Source::Discover),
        ("Artists", library(MediaType::Artist)),
        ("Albums", library(MediaType::Album)),
        ("Tracks", library(MediaType::Track)),
        ("Playlists", library(MediaType::Playlist)),
        ("Radio stations", library(MediaType::Radio)),
        ("Podcasts", library(MediaType::Podcast)),
        ("Audiobooks", library(MediaType::Audiobook)),
        ("Genres", library(MediaType::Genre)),
        ("Favorites", Source::Favorites),
        ("Recently played", Source::RecentlyPlayed),
        ("In progress", Source::InProgress),
        ("Browse music providers", Source::Browse(None)),
    ]
}

const SEARCH_KINDS: [(&str, Option<MediaType>); 9] = [
    ("Everything", None),
    ("Artists", Some(MediaType::Artist)),
    ("Albums", Some(MediaType::Album)),
    ("Tracks", Some(MediaType::Track)),
    ("Playlists", Some(MediaType::Playlist)),
    ("Radio stations", Some(MediaType::Radio)),
    ("Podcasts", Some(MediaType::Podcast)),
    ("Audiobooks", Some(MediaType::Audiobook)),
    ("Genres", Some(MediaType::Genre)),
];

/// A list the user has open, or had before going further in.
struct View {
    title: String,
    source: Source,
    listing: Listing,
    /// The row the user was on.
    row: Option<String>,
}

/// Where the user stays when a list opens.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Open {
    /// Another place: there's nothing to go back to.
    Place,
    /// Further in; going back returns here.
    Inside,
    /// The same list again.
    Again,
}

pub struct MusicPage {
    pub panel: Panel,
    pub search: TextCtrl,
    kind: Choice,
    pub places: ListBox,
    heading: StaticText,
    pub list: QuietList<String>,
    view: RefCell<Option<View>>,
    history: RefCell<Vec<View>>,
    /// Counts openings, so a slow answer doesn't replace what was opened after it.
    openings: Cell<u64>,
    loading_more: Cell<bool>,
}

/// A name for each row that stays with it. The same track can be in a playlist twice.
fn keys(entries: &[Entry]) -> Vec<String> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    let name = |entry: &Entry| match entry {
        Entry::Item(item) if !item.uri.is_empty() => item.uri.clone(),
        Entry::Item(item) => format!("{}/{}/{}", item.provider, item.item_id, item.name),
        Entry::Link { title, .. } => format!("link {title}"),
    };
    entries
        .iter()
        .map(|entry| {
            let name = name(entry);
            let count = seen.entry(name.clone()).or_default();
            *count += 1;
            format!("{name}#{count}")
        })
        .collect()
}

impl MusicPage {
    pub fn new(parent: &Notebook) -> Self {
        let panel = Panel::builder(parent).build();
        let gap = panel.from_dip_int(6);
        let label = |text: &str| StaticText::builder(&panel).with_label(text).build();

        let top = BoxSizer::builder(Orientation::Horizontal).build();
        top.add(&label("&Search for:"), 0, SizerFlag::AlignCenterVertical | SizerFlag::Right, gap);
        let search = TextCtrl::builder(&panel).with_style(TextCtrlStyle::ProcessEnter).build();
        top.add(&search, 1, SizerFlag::AlignCenterVertical | SizerFlag::Right, gap);
        top.add(&label("&Kind:"), 0, SizerFlag::AlignCenterVertical | SizerFlag::Right, gap);
        let kind = Choice::builder(&panel)
            .with_choices(SEARCH_KINDS.iter().map(|(name, _)| (*name).to_owned()).collect())
            .with_selection(Some(0))
            .build();
        top.add(&kind, 0, SizerFlag::AlignCenterVertical, 0);

        let left = BoxSizer::builder(Orientation::Vertical).build();
        left.add(&label("&Browse:"), 0, SizerFlag::Bottom, gap);
        let places = ListBox::builder(&panel)
            .with_choices(places().iter().map(|(name, _)| (*name).to_owned()).collect())
            .with_size(Size::new(panel.from_dip_int(190), -1))
            .build();
        left.add(&places, 1, SizerFlag::Expand, 0);
        let right = BoxSizer::builder(Orientation::Vertical).build();
        let heading = label("Music");
        right.add(&heading, 0, SizerFlag::Bottom | SizerFlag::Expand, gap);
        let list = QuietList::new(&panel, "Music");
        right.add(&list, 1, SizerFlag::Expand, 0);
        let middle = BoxSizer::builder(Orientation::Horizontal).build();
        middle.add_sizer(&left, 0, SizerFlag::Expand | SizerFlag::Right, gap);
        middle.add_sizer(&right, 1, SizerFlag::Expand, 0);

        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        sizer.add_sizer(&top, 0, SizerFlag::Expand | SizerFlag::All, gap);
        sizer.add_sizer(&middle, 1, SizerFlag::Expand | SizerFlag::All, gap);
        panel.set_sizer(sizer, true);
        Self {
            panel,
            search,
            kind,
            places,
            heading,
            list,
            view: RefCell::default(),
            history: RefCell::default(),
            openings: Cell::new(0),
            loading_more: Cell::new(false),
        }
    }

    pub fn bind(app: &Rc<App>) {
        let page = &app.music;
        let weak = Rc::downgrade(app);
        page.search.on_text_enter(move |_| {
            if let Some(app) = weak.upgrade() {
                app.search();
            }
        });
        let weak = Rc::downgrade(app);
        page.places.on_selection_changed(move |_| {
            let Some(app) = weak.upgrade() else { return };
            // Counts as an opening, so that only the last one arrowed to opens.
            let opening = app.music.next_opening();
            let weak = Rc::downgrade(&app);
            spawn_for(&app.frame, async move {
                sleep(REST).await;
                if let Some(app) = weak.upgrade()
                    && app.music.openings.get() == opening
                {
                    app.open_place(false);
                }
            });
        });
        let weak = Rc::downgrade(app);
        page.places.on_item_double_clicked(move |_| {
            if let Some(app) = weak.upgrade() {
                app.open_place(true);
            }
        });
        let weak = Rc::downgrade(app);
        page.list.on_key_down(move |event| {
            let (Some(app), WindowEventData::Keyboard(key)) = (weak.upgrade(), event) else { return false };
            if key.control_down() || key.shift_down() || key.alt_down() {
                return false;
            }
            match key.get_key_code().unwrap_or(0) {
                WXK_RETURN | WXK_NUMPAD_ENTER => app.open_or_play(),
                WXK_BACK => app.go_back(),
                WXK_DELETE | WXK_NUMPAD_DELETE => app.command(id::REMOVE_FROM_PLAYLIST),
                _ => return false,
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
                        menu.append(id::OPEN, "&Open\tEnter", "", ItemKind::Normal);
                    }
                    let editable = app.music.editable_playlist().is_some();
                    append_item_commands(&menu, &item, editable);
                }
                Some(Entry::Link { .. }) => {
                    menu.append(id::OPEN, "&Open\tEnter", "", ItemKind::Normal);
                }
                None => return,
            }
            let mut menu = menu;
            app.music.list.popup_menu(&mut menu);
        });
    }

    fn next_opening(&self) -> u64 {
        self.openings.set(self.openings.get() + 1);
        self.openings.get()
    }

    /// The row the user is on.
    pub fn entry(&self) -> Option<Entry> {
        let index = self.list.selected_index()?;
        self.view.borrow().as_ref()?.listing.entries.get(index).cloned()
    }

    fn editable_playlist(&self) -> Option<Item> {
        self.view.borrow().as_ref()?.source.editable_playlist().cloned()
    }

    fn show(&self, view: View, select: Select<String>) {
        let mixed = view.source.mixed();
        let labels = view.listing.entries.iter().map(|e| e.label(mixed));
        let rows = keys(&view.listing.entries).into_iter().zip(labels).collect();
        self.heading.set_label(&view.title.replace('&', "&&"));
        self.list.set_name(&view.title);
        *self.view.borrow_mut() = Some(view);
        self.list.update_labelled(rows, select);
    }

    /// Forgets everything, for another server or user.
    pub fn reset(&self) {
        self.next_opening();
        self.history.borrow_mut().clear();
        *self.view.borrow_mut() = None;
        self.list.update_labelled(Vec::new(), Select::Start);
    }
}

/// What can be done with `item`, as rows of a context menu.
pub fn append_item_commands(menu: &Menu, item: &Item, in_own_playlist: bool) {
    let add = |id, label: &str| {
        menu.append(id, label, "", ItemKind::Normal);
    };
    let plays = item.playable && item.kind != MediaType::Folder;
    if plays {
        add(id::PLAY, "&Play\tCtrl+Enter");
        add(id::PLAY_REPLACE, "Play and &clear the queue");
        add(id::PLAY_NEXT, "Play &next\tCtrl+Shift+Enter");
        add(id::ADD_TO_QUEUE, "Add to the &queue\tShift+Enter");
        if matches!(item.kind, MediaType::Track | MediaType::Artist | MediaType::Album | MediaType::Playlist) {
            add(id::START_RADIO, "Start a &radio from it");
        }
        menu.append_separator();
    }
    if item.kind == MediaType::Folder {
        return;
    }
    let favorite = if item.favorite { "Remove from &favorites\tCtrl+D" } else { "Add to &favorites\tCtrl+D" };
    add(id::FAVORITE, favorite);
    add(id::IN_LIBRARY, if item.in_library() { "Remove from the &library…" } else { "Add to the &library" });
    if item.kind == MediaType::Track {
        add(id::ADD_TO_PLAYLIST, "Add to a play&list…\tCtrl+L");
    }
    if in_own_playlist {
        add(id::REMOVE_FROM_PLAYLIST, "Re&move from this playlist\tDelete");
    }
    if !item.artists.is_empty() {
        add(id::GO_TO_ARTIST, "Go to the &artist");
    }
    if item.album.is_some() {
        add(id::GO_TO_ALBUM, "Go to the al&bum");
    }
    if matches!(item.kind, MediaType::Track | MediaType::Artist) {
        add(id::SIMILAR, "&Similar");
    }
}

impl App {
    /// Opens the place selected in the list of places.
    pub fn open_place(self: &Rc<Self>, focus: bool) {
        let chosen = self.music.places.get_selection().unwrap_or(0) as usize;
        if let Some((title, source)) = places().into_iter().nth(chosen) {
            self.open(source, title, Open::Place);
        }
        if focus {
            self.music.list.set_focus();
        }
    }

    /// Opens the first place, when there's nothing open yet.
    pub fn open_first(self: &Rc<Self>) {
        if self.music.view.borrow().is_none() {
            self.music.places.set_selection(0, true);
            self.open_place(false);
        }
    }

    pub fn search(self: &Rc<Self>) {
        let text = self.music.search.get_value().trim().to_owned();
        if text.is_empty() {
            return;
        }
        let chosen = self.music.kind.get_selection().unwrap_or(0) as usize;
        let kind = SEARCH_KINDS.get(chosen).and_then(|(_, kind)| *kind);
        let title = format!("Results for {text}");
        self.music.list.set_focus();
        self.open(Source::Search { text, kind }, &title, Open::Inside);
    }

    pub fn open(self: &Rc<Self>, source: Source, title: &str, how: Open) {
        let Some(client) = self.client() else { return self.report("Not connected") };
        let opening = self.music.next_opening();
        self.status(&format!("Loading {title}…"));
        let title = title.to_owned();
        let work = async move {
            let listing = library::list(&client, &source, 0).await;
            (source, listing)
        };
        self.work(work, move |app, (source, listing)| {
            let page = &app.music;
            if page.openings.get() != opening {
                return;
            }
            let listing = match listing {
                Ok(listing) => listing,
                Err(e) => return app.report(&format!("Cannot open {title}: {e}")),
            };
            let select = match how {
                Open::Again => Select::Keep,
                Open::Place | Open::Inside => Select::Start,
            };
            let row = page.list.selected();
            match (how, page.view.take()) {
                (Open::Place, _) => page.history.borrow_mut().clear(),
                (Open::Inside, Some(view)) => page.history.borrow_mut().push(View { row, ..view }),
                _ => {}
            }
            let count = listing.entries.len();
            let more = if listing.next.is_some() { " or more" } else { "" };
            let summary = match count {
                0 => format!("{title}: nothing here"),
                1 => format!("{title}: 1 item"),
                _ => format!("{title}: {count}{more} items"),
            };
            page.show(View { title, source, listing, row: None }, select);
            app.status(&summary);
            // The row the user lands on is read by itself; the title says what list it's in.
            if page.list.has_focus() && how == Open::Inside || count == 0 {
                app.speech.say_after(&summary);
            }
        });
    }

    /// Reads the next page once the user nears the end of the list.
    fn load_more(self: &Rc<Self>) {
        let page = &self.music;
        let near_end = page.list.selected_index().is_some_and(|i| i + AHEAD >= page.list.len());
        let next = page.view.borrow().as_ref().and_then(|v| Some((v.source.clone(), v.listing.next?)));
        let (true, false, Some((source, offset)), Some(client)) =
            (near_end, page.loading_more.get(), next, self.client())
        else {
            return;
        };
        page.loading_more.set(true);
        let opening = page.openings.get();
        let work = async move { library::list(&client, &source, offset).await };
        self.work(work, move |app, listing| {
            let page = &app.music;
            page.loading_more.set(false);
            if page.openings.get() != opening {
                return;
            }
            let listing = match listing {
                Ok(listing) => listing,
                Err(e) => return app.report(&format!("Cannot read more: {e}")),
            };
            let Some(mut view) = page.view.take() else { return };
            view.listing.entries.extend(listing.entries);
            view.listing.next = listing.next;
            page.show(view, Select::Keep);
        });
    }

    pub fn go_back(self: &Rc<Self>) {
        let page = &self.music;
        let Some(mut view) = page.history.borrow_mut().pop() else {
            page.places.set_focus();
            return;
        };
        page.next_opening();
        let select = view.row.take().map_or(Select::Start, Select::Key);
        let title = view.title.clone();
        page.show(view, select);
        self.status(&title);
        self.speech.say_after(&title);
    }

    pub fn refresh_music(self: &Rc<Self>) {
        let view = self.music.view.borrow().as_ref().map(|v| (v.source.clone(), v.title.clone()));
        match view {
            Some((source, title)) => self.open(source, &title, Open::Again),
            None => self.open_first(),
        }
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
                let whole = self.music.view.borrow().as_ref().and_then(|v| v.source.plays_on().cloned());
                match whole {
                    Some(whole) => self.play_media(&whole, None, json!({ "start_item": item.item_id }), &item.name),
                    None => self.play_media(&item, None, Value::Null, &item.name),
                }
            }
            None => {}
        }
    }

    pub fn open_item(self: &Rc<Self>, item: &Item) {
        self.pages.set_selection(0);
        self.music.list.set_focus();
        self.open(Source::Inside(Box::new(item.clone())), &item.title(), Open::Inside);
    }

    /// The item a command is about: the row the user is on, in the page that's open.
    pub fn item_meant(&self) -> Option<Item> {
        match self.pages.selection() {
            0 => self.music.entry().and_then(|e| e.item().cloned()),
            1 => self.queue.selected().and_then(|i| i.media),
            _ => None,
        }
        .filter(|i| i.kind != MediaType::Folder)
    }

    /// Plays `item` on the selected player. Without an `option`, the server does with the
    /// queue what the user has set there for that kind of item.
    pub fn play_media(self: &Rc<Self>, item: &Item, option: Option<&str>, more: Value, name: &str) {
        let Some(player) = self.selected() else { return self.report("No player to play it on") };
        let queue = {
            let live = self.live.borrow();
            live.queue_of(&player).map_or_else(|| live.leader(&player).id.clone(), |q| q.id.clone())
        };
        let mut args = json!({ "queue_id": queue, "media": item.uri });
        if let Some(option) = option {
            args["option"] = option.into();
        }
        if let (Some(args), Value::Object(more)) = (args.as_object_mut(), more) {
            args.extend(more);
        }
        self.send("player_queues/play_media", args, "Cannot play it");
        self.report(&match option {
            Some("next") => format!("{name} plays next"),
            Some("add") => format!("{name} added to the queue"),
            _ => format!("Playing {name} on {}", player.name),
        });
    }

    pub fn play_item(self: &Rc<Self>, option: Option<&str>, more: Value) {
        match self.item_meant() {
            Some(item) if item.playable => self.play_media(&item, option, more, &item.name),
            Some(_) => self.report("It can't be played"),
            None => self.report("Choose something to play first"),
        }
    }

    pub fn toggle_favorite(self: &Rc<Self>) {
        let Some(item) = self.item_meant() else { return self.report("Choose an item first") };
        let favorite = !item.favorite;
        let done = if favorite { "Added to favorites" } else { "Removed from favorites" };
        self.change("music/favorites/set_item", json!({ "item": item.uri, "favorite": favorite }), done);
    }

    pub fn toggle_library(self: &Rc<Self>) {
        let Some(item) = self.item_meant() else { return self.report("Choose an item first") };
        if !item.in_library() {
            return self.change("music/library/add_item", json!({ "item": item.uri }), "Added to the library");
        }
        let question = format!("Remove \"{}\" from your library?", item.name);
        if super::dialogs::confirm(&self.frame, question, crate::APP_NAME) {
            let args = json!({ "media_type": item.kind.id(), "library_item_id": item.item_id });
            self.change("music/library/remove_item", args, "Removed from the library");
        }
    }

    /// Changes something in the library, says `done`, and reads the open list again.
    fn change(self: &Rc<Self>, command: &'static str, args: Value, done: &'static str) {
        self.ask(command, args, move |app, answer| match answer {
            Ok(_) => {
                app.report(done);
                app.refresh_music();
            }
            Err(e) => app.report(&format!("It didn't work: {e}")),
        });
    }

    pub fn add_to_playlist(self: &Rc<Self>) {
        let Some(item) = self.item_meant() else { return self.report("Choose a track first") };
        if item.kind != MediaType::Track {
            return self.report("Only tracks can be added to playlists");
        }
        self.ask("music/playlists/library_items", json!({ "limit": 1000 }), move |app, answer| {
            let playlists = match answer {
                Ok(list) => Item::parse_list(&list).into_iter().filter(|p| p.editable).collect::<Vec<_>>(),
                Err(e) => return app.report(&format!("Cannot read your playlists: {e}")),
            };
            let mut rows = vec!["New playlist…".to_owned()];
            rows.extend(playlists.iter().map(Item::title));
            let title = format!("Add {} to a playlist", item.name);
            let Some(chosen) = one_of(&app.frame, &title, "&Playlist:", "&Add", &rows) else { return };
            let add = move |app: &Rc<Self>, playlist: &Item| {
                let args = json!({ "db_playlist_id": playlist.item_id, "uris": [item.uri] });
                app.change("music/playlists/add_playlist_tracks", args, "Added to the playlist");
            };
            if chosen > 0 {
                return add(app, &playlists[chosen - 1]);
            }
            let Some(name) = wx_utils::prompt_text(&app.frame, "Playlist &name:", "New playlist") else { return };
            app.ask("music/playlists/create_playlist", json!({ "name": name }), move |app, answer| {
                match answer.map(|p| Item::parse(&p)) {
                    Ok(Some(playlist)) => add(app, &playlist),
                    Ok(None) => app.report("Cannot make the playlist"),
                    Err(e) => app.report(&format!("Cannot make the playlist: {e}")),
                }
            });
        });
    }

    pub fn remove_from_playlist(self: &Rc<Self>) {
        let (Some(playlist), Some(item)) = (self.music.editable_playlist(), self.item_meant()) else {
            return self.report("Open one of your playlists and choose a track first");
        };
        let Some(position) = item.position else { return self.report("Its place in the playlist is not known") };
        let question = format!("Remove \"{}\" from \"{}\"?", item.name, playlist.name);
        if super::dialogs::confirm(&self.frame, question, crate::APP_NAME) {
            let args = json!({ "db_playlist_id": playlist.item_id, "positions_to_remove": [position] });
            self.change("music/playlists/remove_playlist_tracks", args, "Removed from the playlist");
        }
    }

    pub fn go_to_artist(self: &Rc<Self>) {
        match self.item_meant().and_then(|i| i.artists.first().cloned()) {
            Some(artist) => self.open_item(&Item { kind: MediaType::Artist, ..artist }),
            None => self.report("It has no artist"),
        }
    }

    pub fn go_to_album(self: &Rc<Self>) {
        match self.item_meant().and_then(|i| i.album) {
            Some(album) => self.open_item(&Item { kind: MediaType::Album, ..*album }),
            None => self.report("It has no album"),
        }
    }

    pub fn show_similar(self: &Rc<Self>) {
        let Some(item) = self.item_meant() else { return self.report("Choose a track or an artist first") };
        let title = format!("Similar to {}", item.name);
        let source = match item.kind {
            MediaType::Track => Source::SimilarTracks(Box::new(item)),
            MediaType::Artist => Source::SimilarArtists(Box::new(item)),
            _ => return self.report("Choose a track or an artist first"),
        };
        self.pages.set_selection(0);
        self.music.list.set_focus();
        self.open(source, &title, Open::Inside);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_track_twice_in_a_playlist_is_two_rows() {
        let track = |uri: &str| Entry::Item(Item::parse(&json!({ "name": "T", "uri": uri })).unwrap());
        let keys = keys(&[track("a"), track("b"), track("a")]);
        assert_eq!(keys, ["a#1", "b#1", "a#2"]);
    }
}
