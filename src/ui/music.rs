//! The music page: one list, from the start list into whatever is opened, and search.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use quiet_list::{QuietList, Select};
use serde_json::{Value, json};
use wxdragon::prelude::*;

use super::{App, MUSIC, PLAYERS, QUEUE};
use super::choosers::one_of;
use super::commands as id;
use crate::library::{self, Entry, Listing, Part, Source};
use crate::model::{Item, MediaType};
use crate::order::Order;
use crate::rows::Rows;

/// Rows from the end at which the next page is read.
const AHEAD: usize = 40;
const HOME_TITLE: &str = "Start";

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
    order: Order,
    listing: Listing,
    /// The row the user was on.
    row: Option<String>,
}

/// Where the user stays when a list opens.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Open {
    /// Further in; going back returns here.
    Inside,
    /// In place of the list that's open; going back skips that one.
    Instead,
    /// The same list again.
    Again,
    /// The same list in another order.
    Sorted,
}

pub struct MusicPage {
    pub panel: Panel,
    /// The search field and its kinds, only there while searching.
    search_row: Panel,
    search: TextCtrl,
    kind: Choice,
    heading: StaticText,
    pub list: QuietList<String>,
    rows: Rc<RefCell<Rows>>,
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
        Entry::Link { title, .. } | Entry::Part { title, .. } => format!("link {title}"),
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
    pub fn new(parent: &Panel, rows: Rc<RefCell<Rows>>) -> Self {
        let panel = Panel::builder(parent).build();
        let gap = panel.from_dip_int(6);

        let search_row = Panel::builder(&panel).build();
        let label = |text: &str| StaticText::builder(&search_row).with_label(text).build();
        let fields = BoxSizer::builder(Orientation::Horizontal).build();
        fields.add(&label("&Search for:"), 0, SizerFlag::AlignCenterVertical | SizerFlag::Right, gap);
        let search = TextCtrl::builder(&search_row).with_style(TextCtrlStyle::ProcessEnter).build();
        fields.add(&search, 1, SizerFlag::AlignCenterVertical | SizerFlag::Right, gap);
        fields.add(&label("&Kind:"), 0, SizerFlag::AlignCenterVertical | SizerFlag::Right, gap);
        let kind = Choice::builder(&search_row)
            .with_choices(SEARCH_KINDS.iter().map(|(name, _)| (*name).to_owned()).collect())
            .with_selection(Some(0))
            .build();
        fields.add(&kind, 0, SizerFlag::AlignCenterVertical, 0);
        search_row.set_sizer(fields, true);
        search_row.show(false);

        let heading = StaticText::builder(&panel).with_label(HOME_TITLE).build();
        let list = QuietList::new(&panel, HOME_TITLE);
        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        sizer.add(&search_row, 0, SizerFlag::Expand | SizerFlag::All, gap);
        sizer.add(&heading, 0, SizerFlag::Expand | SizerFlag::All, gap);
        sizer.add(&list, 1, SizerFlag::Expand | SizerFlag::All, gap);
        panel.set_sizer(sizer, true);
        let page = Self {
            panel,
            search_row,
            search,
            kind,
            heading,
            list,
            rows,
            view: RefCell::default(),
            history: RefCell::default(),
            openings: Cell::new(0),
            loading_more: Cell::new(false),
        };
        page.reset();
        page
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
        page.search_row.on_char_hook(move |event| {
            let WindowEventData::Keyboard(key) = &event else { return };
            if key.get_key_code() == Some(WXK_ESCAPE)
                && let Some(app) = weak.upgrade()
            {
                event.skip(false);
                app.leave_search();
            } else {
                event.skip(true);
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
                    let view = app.music.view.borrow();
                    let source = view.as_ref().map_or(&Source::Home, |v| &v.source);
                    append_item_commands(&menu, &item, Over::Music(source));
                }
                Some(Entry::Link { .. } | Entry::Part { .. }) => {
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
        let wording = self.rows.borrow();
        let labels = view.listing.entries.iter().map(|e| e.label(&wording, mixed));
        let rows = keys(&view.listing.entries).into_iter().zip(labels).collect();
        drop(wording);
        self.heading.set_label(&view.title.replace('&', "&&"));
        self.list.set_name(&view.title);
        *self.view.borrow_mut() = Some(view);
        self.list.update_labelled(rows, select);
        // Not taken away from under someone typing.
        let searching = self.showing(|s| matches!(s, Source::Search { .. }));
        self.show_search(searching || self.search.has_focus() || self.kind.has_focus());
    }

    /// Words the rows anew, after a change in what they say.
    pub fn reword(&self) {
        if let Some(view) = self.view.take() {
            self.show(view, Select::Keep);
        }
    }

    fn show_search(&self, on: bool) {
        if self.search_row.is_shown() != on {
            self.search_row.show(on);
            self.panel.layout();
        }
    }

    /// Whether `test` is true of what the open list shows.
    fn showing(&self, test: impl FnOnce(&Source) -> bool) -> bool {
        self.view.borrow().as_ref().is_some_and(|v| test(&v.source))
    }

    /// Back to the start list, with nothing to go back to.
    pub fn reset(&self) {
        self.next_opening();
        self.history.borrow_mut().clear();
        let listing = Listing::whole(library::home());
        self.show(View { title: HOME_TITLE.into(), source: Source::Home, order: Order::Own, listing, row: None }, Select::Start);
    }

    /// F6 and Tab stop here first while the search field is there.
    pub fn in_search(&self) -> bool {
        self.search.has_focus() || self.kind.has_focus()
    }
}

/// Which list a context menu is over.
#[derive(Clone, Copy)]
pub enum Over<'a> {
    Music(&'a Source),
    Queue,
}

/// What can be done with `item`, as rows of a context menu. Only what applies to it there.
pub fn append_item_commands(menu: &Menu, item: &Item, over: Over) {
    let add = |id, label: &str| {
        menu.append(id, label, "", ItemKind::Normal);
    };
    // The queue has its own ways to play what's in it.
    if matches!(over, Over::Music(_)) && item.playable && item.kind != MediaType::Folder {
        add(id::PLAY, "&Play\tCtrl+Enter");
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
    if matches!(over, Over::Music(source) if source.editable_playlist().is_some()) {
        add(id::REMOVE_FROM_PLAYLIST, "Re&move from this playlist\tDelete");
    }
    // Not to where the user is already.
    let open = |other: &Item| matches!(over, Over::Music(Source::Inside(here)) if here.uri == other.uri);
    if item.artists.first().is_some_and(|artist| !open(artist)) {
        add(id::GO_TO_ARTIST, "Go to the &artist");
    }
    if item.album.as_ref().is_some_and(|album| !open(album)) {
        add(id::GO_TO_ALBUM, "Go to the al&bum");
    }
    // An artist has its similar ones inside.
    if item.kind == MediaType::Track {
        add(id::SIMILAR, "&Similar tracks");
    }
}

impl App {
    /// Goes to the start list, wherever the user is.
    pub fn go_home(self: &Rc<Self>) {
        let was_there = self.music.list.has_focus();
        self.show_page(MUSIC);
        self.music.reset();
        self.status(HOME_TITLE);
        if was_there {
            // The list keeps the focus, so only the row would be read.
            self.speech.say_after(HOME_TITLE);
        }
    }

    /// Brings up the search field.
    pub fn start_search(self: &Rc<Self>) {
        self.show_page(MUSIC);
        self.music.show_search(true);
        self.music.search.set_focus();
        self.music.search.select_all();
    }

    /// Escape in the search field: back to the list, and the field goes unless results are open.
    fn leave_search(&self) {
        self.music.list.set_focus();
        self.music.show_search(self.music.showing(|s| matches!(s, Source::Search { .. })));
    }

    pub fn search(self: &Rc<Self>) {
        let text = self.music.search.get_value().trim().to_owned();
        if text.is_empty() {
            return;
        }
        let chosen = self.music.kind.get_selection().unwrap_or(0) as usize;
        let kind = SEARCH_KINDS.get(chosen).and_then(|(_, kind)| *kind);
        let title = format!("Results for {text}");
        // Going back from the second search leads to where the first one started.
        let again = self.music.showing(|s| matches!(s, Source::Search { .. }));
        self.open(Source::Search { text, kind }, &title, if again { Open::Instead } else { Open::Inside });
    }

    pub fn open(self: &Rc<Self>, source: Source, title: &str, how: Open) {
        let order = self.order_of(&source);
        self.open_in(source, order, title, how);
    }

    /// The order the user chose for lists like `source`, or the usual one.
    fn order_of(&self, source: &Source) -> Order {
        let orders = source.orders();
        let config = self.config.borrow();
        let chosen = source.order_key().and_then(|key| Order::from_id(config.orders.get(&key)?));
        chosen.filter(|o| orders.contains(o)).or_else(|| orders.first().copied()).unwrap_or(Order::Own)
    }

    fn open_in(self: &Rc<Self>, source: Source, order: Order, title: &str, how: Open) {
        let Some(client) = self.client() else { return self.report("Not connected") };
        let opening = self.music.next_opening();
        self.status(&format!("Loading {title}…"));
        let title = title.to_owned();
        let work = async move {
            let listing = library::list(&client, &source, order, 0).await;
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
                Open::Inside | Open::Instead | Open::Sorted => Select::Start,
            };
            let row = page.list.selected();
            if let (Open::Inside, Some(view)) = (how, page.view.take()) {
                page.history.borrow_mut().push(View { row, ..view });
            }
            let count = listing.entries.len();
            let more = if listing.next.is_some() { " or more" } else { "" };
            let summary = match count {
                0 => format!("{title}: nothing here"),
                1 => format!("{title}: 1 item"),
                _ => format!("{title}: {count}{more} items"),
            };
            // The usual order goes without saying, unless it was just asked for.
            let usual = source.orders().first().is_none_or(|usual| *usual == order);
            let summary = if count > 1 && (!usual || how == Open::Sorted) {
                format!("{summary}, {}", order.sorted())
            } else {
                summary
            };
            page.show(View { title, source, order, listing, row: None }, select);
            if count > 0 && page.in_search() && page.showing(|s| matches!(s, Source::Search { .. })) {
                // Found something, so on to it. Otherwise the user can change what they typed.
                page.list.set_focus();
            }
            app.status(&summary);
            // The row the user lands on is read by itself; the title says what list it's in.
            if page.list.has_focus() && how != Open::Again || count == 0 {
                app.speech.say_after(&summary);
            }
        });
    }

    /// Reads the next page once the user nears the end of the list.
    fn load_more(self: &Rc<Self>) {
        let page = &self.music;
        let near_end = page.list.selected_index().is_some_and(|i| i + AHEAD >= page.list.len());
        let next = page.view.borrow().as_ref().and_then(|v| Some((v.source.clone(), v.order, v.listing.next?)));
        let (true, false, Some((source, order, offset)), Some(client)) =
            (near_end, page.loading_more.get(), next, self.client())
        else {
            return;
        };
        page.loading_more.set(true);
        let opening = page.openings.get();
        let work = async move { library::list(&client, &source, order, offset).await };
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
            self.speech.say("This is the start");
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
        let view = self.music.view.borrow().as_ref().map(|v| (v.source.clone(), v.order, v.title.clone()));
        if let Some((source, order, title)) = view.filter(|(source, ..)| *source != Source::Home) {
            self.open_in(source, order, &title, Open::Again);
        }
    }

    /// Asks what order the open list should have, and remembers it for lists like it.
    pub fn sort_music(self: &Rc<Self>) {
        let view = self.music.view.borrow().as_ref().map(|v| (v.source.clone(), v.order, v.title.clone()));
        let orders = view.as_ref().map_or(&[][..], |(source, ..)| source.orders());
        let Some((source, order, title)) = view.filter(|_| self.pages.open() == MUSIC && !orders.is_empty()) else {
            return self.report("This list can't be sorted");
        };
        let rows: Vec<_> = orders.iter().map(|o| o.label().to_owned()).collect();
        let now = orders.iter().position(|o| *o == order).unwrap_or(0);
        let Some(chosen) = one_of(&self.frame, &format!("Sort {title}"), "Sort &by:", "&Sort", &rows, now) else {
            return;
        };
        let chosen = orders[chosen];
        if chosen == order {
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
        self.open_in(source, chosen, &title, Open::Sorted);
    }

    /// Enter: goes into what has something inside, and plays the rest.
    pub fn open_or_play(self: &Rc<Self>) {
        match self.music.entry() {
            Some(Entry::Part { part: Part::Search, .. }) => self.start_search(),
            Some(Entry::Part { part: Part::Queue, .. }) => self.show_page(QUEUE),
            Some(Entry::Part { part: Part::Players, .. }) => self.show_page(PLAYERS),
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
                    v.order.ask(&v.source, &mut args);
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
        self.open(Source::Inside(Box::new(item.clone())), &item.title(), Open::Inside);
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
            let Some(chosen) = one_of(&app.frame, &title, "&Playlist:", "&Add", &rows, 0) else { return };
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
        let Some(item) = self.item_meant().filter(|i| i.kind == MediaType::Track) else {
            return self.report("Choose a track first");
        };
        let title = format!("Similar to {}", item.name);
        let source = Source::SimilarTracks(Box::new(item));
        self.show_page(MUSIC);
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
