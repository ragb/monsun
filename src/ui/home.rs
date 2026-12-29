//! The start screen: a few short lists of music to go on with, and the ways into the rest.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use quiet_list::{QuietList, Select};
use wxdragon::prelude::*;

use super::App;
use super::commands as id;
use super::music::{Over, append_item_commands, keys};
use crate::library::{self, Entry, HomeRow, Source};
use crate::rows::Rows;

/// How long the recommendations stay as they are when the user comes back.
const FRESH: Duration = Duration::from_secs(600);

const CONTINUE: usize = 0;
const LIBRARY: usize = 1;
const DISCOVER: usize = 2;

struct Shelf {
    panel: Panel,
    list: QuietList<String>,
    rows: RefCell<Vec<HomeRow>>,
}

impl Shelf {
    fn new(parent: &Panel, title: &str) -> Self {
        let panel = Panel::builder(parent).build();
        let heading = StaticText::builder(&panel).with_label(title).build();
        let list = QuietList::new(&panel, title);
        let gap = panel.from_dip_int(6);
        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        sizer.add(&heading, 0, SizerFlag::Expand | SizerFlag::All, gap);
        sizer.add(&list, 1, SizerFlag::Expand | SizerFlag::All, gap);
        panel.set_sizer(sizer, true);
        Self {
            panel,
            list,
            rows: RefCell::default(),
        }
    }

    fn show(&self, rows: Vec<HomeRow>, wording: &Rows) {
        let label = |row: &HomeRow| match &row.from {
            Some(from) => tr!(
                "{row}, from {from}",
                row = row.entry.label(wording, true),
                from
            ),
            None => row.entry.label(wording, true),
        };
        let names = keys(rows.iter().map(|r| &r.entry));
        self.list.update_labelled(
            names.into_iter().zip(rows.iter().map(label)).collect(),
            Select::Keep,
        );
        self.rows.replace(rows);
    }
}

pub struct Home {
    pub panel: Panel,
    shelves: [Shelf; 3],
    /// The list the user is on, or was last.
    at: Cell<usize>,
    /// Counts readings, so a slow answer doesn't replace a newer one.
    readings: Cell<u64>,
    recommended: Cell<Option<Instant>>,
    /// Whether the music to go on with was there before, so the user isn't taken to it again.
    landed: Cell<bool>,
}

impl Home {
    pub fn new(parent: &Panel) -> Self {
        let panel = Panel::builder(parent).build();
        let shelves = [
            tr!("Continue listening"),
            tr!("Your library"),
            tr!("Discover"),
        ]
        .map(|title| Shelf::new(&panel, title));
        let top = BoxSizer::builder(Orientation::Horizontal).build();
        top.add(&shelves[CONTINUE].panel, 3, SizerFlag::Expand, 0);
        top.add(&shelves[LIBRARY].panel, 2, SizerFlag::Expand, 0);
        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        sizer.add_sizer(&top, 1, SizerFlag::Expand, 0);
        sizer.add(&shelves[DISCOVER].panel, 1, SizerFlag::Expand, 0);
        panel.set_sizer(sizer, true);
        let home = Self {
            panel,
            shelves,
            at: Cell::new(CONTINUE),
            readings: Cell::new(0),
            recommended: Cell::new(None),
            landed: Cell::new(false),
        };
        home.clear();
        home
    }

    pub fn bind(app: &Rc<App>) {
        for shelf in &app.music.home.shelves {
            let list = &shelf.list;
            let weak = Rc::downgrade(app);
            list.on_key_down(move |event| {
                let (Some(app), WindowEventData::Keyboard(key)) = (weak.upgrade(), event) else {
                    return false;
                };
                if key.control_down() || key.shift_down() || key.alt_down() {
                    return false;
                }
                match key.get_key_code() {
                    Some(WXK_RETURN | WXK_NUMPAD_ENTER) => app.open_or_play(),
                    Some(WXK_BACK) => app.go_back(),
                    _ => return false,
                }
                true
            });
            let weak = Rc::downgrade(app);
            list.on_activate(move || {
                if let Some(app) = weak.upgrade() {
                    app.open_or_play();
                }
            });
            let weak = Rc::downgrade(app);
            list.on_space(move || {
                if let Some(app) = weak.upgrade() {
                    app.command(id::PLAY_PAUSE);
                }
            });
            let weak = Rc::downgrade(app);
            list.on_context_menu(move || {
                let Some(app) = weak.upgrade() else { return };
                let home = &app.music.home;
                let Some(entry) = home.entry() else { return };
                let mut menu = Menu::builder().build();
                if entry.item().is_none_or(|item| item.kind.opens()) {
                    menu.append(id::OPEN, &menu!("&Open\tEnter"), "", ItemKind::Normal);
                }
                if let Some(item) = entry.item() {
                    append_item_commands(&menu, item, Over::Music(&Source::Home, false));
                }
                home.shelves[home.at()].list.popup_menu(&mut menu);
            });
        }
    }

    /// The list the user is on, or was last if the focus is elsewhere.
    fn at(&self) -> usize {
        if let Some(at) = self.shelves.iter().position(|s| s.list.has_focus()) {
            self.at.set(at);
        }
        self.at.get()
    }

    pub fn entry(&self) -> Option<Entry> {
        let shelf = &self.shelves[self.at()];
        let index = shelf.list.selected_index()?;
        shelf.rows.borrow().get(index).map(|row| row.entry.clone())
    }

    pub fn has_focus(&self) -> bool {
        self.shelves.iter().any(|s| s.list.has_focus())
    }

    /// Goes to the list the user was on, or to the library if that one is empty.
    pub fn set_focus(&self) {
        self.go_to(self.at());
    }

    fn go_to(&self, at: usize) {
        let at = if self.shelves[at].rows.borrow().is_empty() {
            LIBRARY
        } else {
            at
        };
        self.at.set(at);
        self.shelves[at].list.set_focus();
    }

    /// Goes to the first row of the first list, as when the app starts.
    pub fn go_to_top(&self) {
        for shelf in &self.shelves {
            let first = shelf
                .rows
                .borrow()
                .first()
                .and_then(|row| keys([&row.entry]).pop());
            shelf.list.select(first.as_ref());
        }
        self.go_to(CONTINUE);
    }

    /// With nothing of an account in it.
    pub fn clear(&self) {
        self.readings.set(self.readings.get() + 1);
        self.recommended.set(None);
        self.landed.set(false);
        self.at.set(CONTINUE);
        let wording = Rows::default();
        self.fill(CONTINUE, Vec::new(), &wording);
        self.fill(LIBRARY, library::home(), &wording);
        self.fill(DISCOVER, vec![library::all_recommendations()], &wording);
    }

    pub fn reword(&self, wording: &Rows) {
        for shelf in &self.shelves {
            let rows = shelf.rows.borrow().clone();
            shelf.show(rows, wording);
        }
    }

    /// Lists with nothing in them go, but never from under the user.
    fn fill(&self, at: usize, rows: Vec<HomeRow>, wording: &Rows) {
        let shelf = &self.shelves[at];
        let empty = rows.is_empty();
        if empty && shelf.list.has_focus() {
            self.shelves[LIBRARY].list.set_focus();
        }
        shelf.show(rows, wording);
        if shelf.panel.is_shown() == empty {
            shelf.panel.show(!empty);
            self.panel.layout();
        }
    }
}

impl App {
    /// Reads what's on the start screen: always the music to go on with, which changes as the
    /// user listens, and the recommendations if they're old or `all` is asked for.
    pub fn refresh_home(self: &Rc<Self>, all: bool) {
        let Some(client) = self.client() else { return };
        let home = &self.music.home;
        let reading = home.readings.get() + 1;
        home.readings.set(reading);
        let going_on = client.clone();
        self.work(
            async move { library::going_on(&going_on).await },
            move |app, rows| {
                let home = &app.music.home;
                if home.readings.get() != reading {
                    return;
                }
                let rows = match rows {
                    Ok(rows) => rows,
                    Err(e) => return tracing::warn!("cannot read the music to go on with: {e}"),
                };
                let there = !rows.is_empty();
                home.fill(CONTINUE, rows, &app.rows.borrow());
                // At the start there was only the library to be on. Someone who has begun to
                // use it isn't taken away from it.
                let library = &home.shelves[LIBRARY].list;
                if there
                    && !home.landed.replace(true)
                    && library.has_focus()
                    && library.selected_index() == Some(0)
                {
                    home.at.set(CONTINUE);
                    home.shelves[CONTINUE].list.set_focus();
                }
            },
        );
        if !all
            && home
                .recommended
                .get()
                .is_some_and(|at| at.elapsed() < FRESH)
        {
            return;
        }
        home.recommended.set(Some(Instant::now()));
        self.work(
            async move { library::discover(&client).await },
            move |app, rows| match rows {
                // Read again only when they're old, so an answer from before is as good.
                Ok(rows) if app.is_connected() => {
                    app.music.home.fill(DISCOVER, rows, &app.rows.borrow())
                }
                Ok(_) => {}
                Err(e) => {
                    app.music.home.recommended.set(None);
                    tracing::warn!("cannot read the recommendations: {e}");
                }
            },
        );
    }
}
