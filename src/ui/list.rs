//! A list that looks like what's in it: a table of tracks, covers, or plain lines. Tables and
//! covers are what the system has: list views on Windows, and on macOS a data view for tables
//! and buttons with pictures for covers.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use quiet_list::{QuietList, Select};
use wxdragon::prelude::*;
use wxdragon::widgets::list_ctrl::image_list_type;

use super::App;
use super::covers::{Covers, Did};
use super::group::Move;
use super::music::starts_with;
use super::pictures::{self, blank};
use crate::platform;

/// How wide covers are, in unscaled pixels.
const COVER: i32 = 112;
/// How wide the pictures in a table are.
const SMALL: i32 = 32;
/// How many of those are kept before a list that starts over starts them over too.
const SMALL_KEPT: usize = 500;
/// Room between covers, for the names under them too.
const APART: (i32, i32) = (40, 56);
/// A space this soon after a letter is part of a name being typed.
const TYPING_PAUSE: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Row {
    /// Names the row for as long as it's there.
    pub key: String,
    /// All of it as one line.
    pub label: String,
    /// The same in the columns of a table.
    pub cells: Vec<String>,
    pub image: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub enum Look {
    #[default]
    Lines,
    /// With these headings. The first is what screen readers start with and typing looks for.
    Table(Vec<String>),
    Covers,
}

type Act = RefCell<Option<Rc<dyn Fn()>>>;
type KeyHook = Rc<dyn Fn(&WindowEventData) -> bool>;
type Show = Box<dyn FnOnce(&Bitmap)>;
type Loader = Rc<dyn Fn(&str, u32, Show)>;

/// A control with its label, which screen readers take its name from.
struct Part {
    panel: Panel,
    label: StaticText,
}

/// The table: a list view where that's the system's own, and a data view where that is.
#[derive(Clone, Copy)]
enum Table {
    Report(ListCtrl),
    Data(DataViewListCtrl),
}

/// The covers: an icon view where that's the system's own, and buttons where it isn't.
enum CoverView {
    Icons(ListCtrl),
    Buttons(Rc<Covers>),
}

/// The control that shows the rows now.
enum Shown<'a> {
    Lines(&'a QuietList<String>),
    /// A table or icon view.
    List(ListCtrl),
    Data(DataViewListCtrl),
    Buttons(&'a Covers),
}

struct Inner {
    look: RefCell<Look>,
    lines: (Part, QuietList<String>),
    table: (Part, Table),
    covers: (Part, CoverView),
    /// What the table or the covers show. The lines keep their own.
    rows: RefCell<Vec<Row>>,
    /// Where each picture is among those the table or the covers have.
    pictures: RefCell<HashMap<String, i32>>,
    /// Whether the table has pictures: once one of its rows does.
    small: Cell<bool>,
    /// Counts the sets of pictures, so that one on its way doesn't end up in another.
    sets: Cell<u64>,
    /// How many columns the data view has.
    columns: Cell<usize>,
    /// What screen readers call the list.
    name: RefCell<String>,
    /// While the app changes the rows rather than the user.
    busy: Cell<bool>,
    /// Whether the one row says what's happening, such as that the rows are on their way,
    /// rather than being one.
    note: Cell<bool>,
    typed: Cell<Option<Instant>>,
    /// What's been typed to go to a row, where the control doesn't do it itself.
    finding: RefCell<String>,
    menu_by_key: Cell<bool>,
    selection_changed: Act,
    activate: Act,
    context_menu: Act,
    space: Act,
    key: RefCell<Option<KeyHook>>,
    loader: RefCell<Option<Loader>>,
}

pub struct List {
    pub panel: Panel,
    inner: Rc<Inner>,
}

impl Part {
    fn new(parent: &Panel, name: &str, large: bool) -> Self {
        let panel = Panel::builder(parent).build();
        let label = StaticText::builder(&panel).with_label(name).build();
        if let Some(mut font) = panel.get_font().filter(|_| large) {
            font.set_point_size(font.get_point_size() * 3 / 2);
            font.make_bold();
            label.set_font(&font);
        }
        Self { panel, label }
    }

    fn finish(&self, control: &impl WxWidget) {
        let gap = self.panel.from_dip_int(6);
        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        sizer.add(&self.label, 0, SizerFlag::Expand | SizerFlag::All, gap);
        sizer.add(control, 1, SizerFlag::Expand | SizerFlag::All, gap);
        self.panel.set_sizer(sizer, true);
    }
}

impl Inner {
    fn run(act: &Act) {
        let act = act.borrow().clone();
        if let Some(act) = act {
            act();
        }
    }

    fn shown(&self) -> Shown<'_> {
        match &*self.look.borrow() {
            Look::Lines => Shown::Lines(&self.lines.1),
            Look::Table(_) => match self.table.1 {
                Table::Report(control) => Shown::List(control),
                Table::Data(control) => Shown::Data(control),
            },
            Look::Covers => match &self.covers.1 {
                CoverView::Icons(control) => Shown::List(*control),
                CoverView::Buttons(covers) => Shown::Buttons(covers),
            },
        }
    }

    fn selected_index(&self) -> Option<usize> {
        match self.shown() {
            Shown::Lines(lines) => lines.selected_index(),
            Shown::List(control) => usize::try_from(control.get_first_selected_item()).ok(),
            Shown::Data(control) => control.get_selected_row(),
            Shown::Buttons(covers) => covers.selected(),
        }
    }

    fn select_index(&self, index: usize) {
        if self.selected_index() == Some(index) {
            return;
        }
        match self.shown() {
            Shown::Lines(_) => {}
            Shown::List(control) => {
                let state = ListItemState::Selected | ListItemState::Focused;
                control.set_item_state(index as i64, state, state);
                control.ensure_visible(index as i64);
            }
            Shown::Data(control) => {
                control.select_row(index);
                if let Some(item) = control.row_to_item(index) {
                    control.set_current_item(&item);
                    control.ensure_visible(&item);
                }
            }
            Shown::Buttons(covers) => covers.select(index),
        }
    }

    fn part(&self) -> &Part {
        match &*self.look.borrow() {
            Look::Lines => &self.lines.0,
            Look::Table(_) => &self.table.0,
            Look::Covers => &self.covers.0,
        }
    }

    fn set_focus(&self) {
        match self.shown() {
            Shown::Lines(lines) => lines.set_focus(),
            Shown::List(control) => control.set_focus(),
            Shown::Data(control) => control.set_focus(),
            Shown::Buttons(covers) => covers.set_focus(),
        }
    }

    /// A key on the table or the covers. Gives whether it did something.
    fn pressed(&self, event: &WindowEventData) -> bool {
        let WindowEventData::Keyboard(key) = event else {
            return false;
        };
        let code = key.get_key_code().unwrap_or(0);
        let plain = !key.control_down() && !key.alt_down() && !key.shift_down();
        let typing = (self.typed.get()).is_some_and(|at: Instant| at.elapsed() < TYPING_PAUSE);
        let hook = self.key.borrow().clone();
        let letter = u32::try_from(code)
            .ok()
            .and_then(char::from_u32)
            .is_some_and(char::is_alphanumeric);
        if letter && !key.control_down() && !key.alt_down() {
            self.typed.set(Some(Instant::now()));
        }
        if hook.is_some_and(|hook| hook(event)) {
            return true;
        }
        if code == WXK_WINDOWS_MENU || (code == WXK_F10 && key.shift_down()) {
            self.menu_by_key.set(true);
            Self::run(&self.context_menu);
            return true;
        }
        if plain && code == WXK_SPACE && !typing {
            Self::run(&self.space);
            return true;
        }
        match self.shown() {
            Shown::Buttons(covers) => {
                if let Some(to) = Move::of(key) {
                    covers.go(to);
                    return true;
                }
                // A button would wait for a space.
                if plain && matches!(code, WXK_RETURN | WXK_NUMPAD_ENTER) {
                    Self::run(&self.activate);
                    return true;
                }
            }
            Shown::Data(_) => {}
            // Those go to the row typed for themselves.
            Shown::Lines(_) | Shown::List(_) => return false,
        }
        let letter = u32::try_from(code).ok().and_then(char::from_u32);
        // Not the keys past the letters, such as the arrows.
        let letter = letter.filter(|c| c.is_ascii_alphanumeric());
        match letter.filter(|_| !key.control_down() && !key.alt_down()) {
            Some(letter) => self.find(letter, typing),
            None => false,
        }
    }

    /// Goes to the next row that starts with what's being typed, where the control doesn't.
    fn find(&self, letter: char, typing: bool) -> bool {
        let text = {
            let mut text = self.finding.borrow_mut();
            if !typing {
                text.clear();
            }
            text.extend(letter.to_lowercase());
            text.clone()
        };
        let rows = self.rows.borrow();
        if rows.is_empty() {
            return true;
        }
        // One letter goes on to the next; more of them may still be this one.
        let from = self.selected_index().unwrap_or(0) + usize::from(text.chars().count() == 1);
        let found = (0..rows.len())
            .map(|i| (from + i) % rows.len())
            .find(|i| starts_with(rows[*i].cells.first().unwrap_or(&rows[*i].label), &text));
        drop(rows);
        if let Some(index) = found.filter(|i| Some(*i) != self.selected_index()) {
            self.busy.set(true);
            self.select_index(index);
            self.busy.set(false);
            Self::run(&self.selection_changed);
        }
        true
    }

    /// The list view that's shown, if it has pictures: how wide they are, and which of its two
    /// sets they're in.
    fn pictured(&self) -> Option<(ListCtrl, i32, i32)> {
        let Shown::List(control) = self.shown() else {
            return None;
        };
        let (side, kind) = if *self.look.borrow() == Look::Covers {
            (COVER, image_list_type::NORMAL)
        } else {
            (SMALL, image_list_type::SMALL)
        };
        let has = kind == image_list_type::NORMAL || self.small.get();
        (has && pictures::shown()).then(|| (control, control.from_dip_int(side), kind))
    }

    /// Takes the pictures out of the table, whose rows are as low as their text then.
    fn without_small(&self) {
        if let Table::Report(control) = self.table.1
            && self.small.replace(false)
        {
            let none = ImageList::new(1, 1, false, 1);
            none.add_bitmap(&blank(1));
            control.set_image_list(none, image_list_type::SMALL);
        }
    }

    /// Starts the table's pictures anew while it has rows, each of which is asked for again.
    fn renew_small(&self) {
        self.small.set(true);
        self.clear_pictures();
        for row in &mut *self.rows.borrow_mut() {
            // What no row has.
            row.image = Some(String::new());
        }
    }

    /// Starts the pictures anew, with only the one for rows without.
    fn clear_pictures(&self) {
        self.pictures.borrow_mut().clear();
        self.sets.set(self.sets.get() + 1);
        let Some((control, side, kind)) = self.pictured() else {
            return;
        };
        let pictures = ImageList::new(side, side, false, 1);
        pictures.add_bitmap(&blank(side as u32));
        control.set_image_list(pictures, kind);
        if kind == image_list_type::SMALL {
            return;
        }
        let apart = (control.from_dip_int(APART.0), control.from_dip_int(APART.1));
        platform::space_icons(&control, Size::new(side + apart.0, side + apart.1));
    }

    /// Has the picture of row `index` shown, once it's there.
    fn ask_picture(self: &Rc<Self>, index: usize) {
        let Some((control, side, kind)) = self.pictured() else {
            return;
        };
        let Some(image) = self.rows.borrow()[index].image.clone() else {
            control.set_item_image(index as i64, 0);
            return;
        };
        let known = self.pictures.borrow().get(&image).copied();
        control.set_item_image(index as i64, known.unwrap_or(0));
        let loader = self.loader.borrow().clone();
        let (None, Some(load)) = (known, loader) else {
            return;
        };
        self.pictures.borrow_mut().insert(image.clone(), 0);
        let (weak, set) = (Rc::downgrade(self), self.sets.get());
        let name = image.clone();
        let show = move |cover: &Bitmap| {
            let Some(list) = weak.upgrade().filter(|list| list.sets.get() == set) else {
                return;
            };
            let place = control
                .get_image_list(kind)
                .map_or(-1, |pictures| pictures.add_bitmap(cover));
            if place < 0 {
                return;
            }
            list.pictures.borrow_mut().insert(name.clone(), place);
            for (i, row) in list.rows.borrow().iter().enumerate() {
                if row.image.as_ref() == Some(&name) {
                    control.set_item_image(i as i64, place);
                }
            }
        };
        load(&image, side as u32, Box::new(show));
    }

    /// Changes the control's rows into `rows`, touching only what differs: screen readers may
    /// read again whatever is put back.
    fn replace(self: &Rc<Self>, control: ListCtrl, rows: Vec<Row>) {
        let covers = *self.look.borrow() == Look::Covers;
        let blank = self.pictured().map(|_| 0);
        let before = self.rows.replace(rows);
        let count = self.rows.borrow().len();
        for index in (count..before.len()).rev() {
            control.delete_item(index as i64);
        }
        for index in 0..count {
            let at = index as i64;
            let old = before.get(index);
            let row = self.rows.borrow()[index].clone();
            if covers {
                match old {
                    None => {
                        control.insert_item(at, &row.label, blank);
                    }
                    Some(old) if old.label != row.label => control.set_item_text(at, &row.label),
                    _ => {}
                }
                if old.is_none_or(|old| old.image != row.image) {
                    self.ask_picture(index);
                }
                continue;
            }
            for (column, text) in row.cells.iter().enumerate() {
                if column == 0 && old.is_none() {
                    control.insert_item(at, text, blank);
                } else if old.and_then(|old| old.cells.get(column)) != Some(text) {
                    control.set_item_text_by_column(at, column as i32, text);
                }
            }
            if old.is_none_or(|old| old.image != row.image) {
                self.ask_picture(index);
            }
        }
    }

    /// The same for a data view.
    fn replace_data(&self, control: DataViewListCtrl, rows: Vec<Row>) {
        let columns = self.columns.get();
        let before = self.rows.replace(rows);
        let rows = self.rows.borrow();
        for index in (rows.len()..before.len()).rev() {
            control.delete_item(index);
        }
        for (index, row) in rows.iter().enumerate() {
            // It has as many values as columns, or it fails.
            let cell = |column: usize| row.cells.get(column).map_or("", String::as_str);
            match before.get(index) {
                None => {
                    let cells: Vec<Variant> = (0..columns).map(|c| cell(c).into()).collect();
                    control.insert_item(index, &cells);
                }
                Some(old) => {
                    for column in 0..columns {
                        if old.cells.get(column).map_or("", String::as_str) != cell(column) {
                            control.set_text_value(index, column, cell(column));
                        }
                    }
                }
            }
        }
    }

    fn update(self: &Rc<Self>, rows: Vec<Row>, select: &Select<String>) {
        let control = match self.shown() {
            Shown::Lines(lines) => {
                let rows = rows.into_iter().map(|r| (r.key, r.label)).collect();
                return lines.update_labelled(rows, select.clone());
            }
            Shown::List(control) => Some(control),
            Shown::Data(_) | Shown::Buttons(_) => None,
        };
        let was = self.selected();
        let index = self.selected_index();
        let place = |key: &String| rows.iter().position(|r| r.key == *key);
        let to = match select {
            Select::Start => 0,
            Select::Key(key) => place(key).unwrap_or(0),
            // The row that took its place, if it's gone.
            Select::Keep => was.as_ref().and_then(place).or(index).unwrap_or(0),
        }
        .min(rows.len().saturating_sub(1));
        self.busy.set(true);
        let more = rows.len() > self.rows.borrow().len() + 20;
        match (control, self.shown()) {
            (Some(control), _) => {
                if *select != Select::Keep && *self.look.borrow() == Look::Covers {
                    control.delete_all_items();
                    self.rows.borrow_mut().clear();
                    self.clear_pictures();
                }
                if *self.look.borrow() != Look::Covers {
                    let first = !self.small.get() && rows.iter().any(|row| row.image.is_some());
                    let full = self.pictures.borrow().len() > SMALL_KEPT;
                    if first || (full && *select != Select::Keep) {
                        self.renew_small();
                    }
                }
                if more {
                    control.freeze();
                }
                self.replace(control, rows);
            }
            (None, Shown::Data(control)) => {
                if more {
                    control.freeze();
                }
                self.replace_data(control, rows);
            }
            (None, Shown::Buttons(covers)) => {
                if more {
                    covers.scroll.freeze();
                }
                let load = self.loader.borrow().clone();
                covers.update(&rows, *select == Select::Keep, load.as_ref());
                self.rows.replace(rows);
            }
            (None, Shown::Lines(_) | Shown::List(_)) => {}
        }
        if !self.rows.borrow().is_empty() {
            self.select_index(to);
        }
        if more {
            match self.shown() {
                Shown::List(control) => control.thaw(),
                Shown::Data(control) => control.thaw(),
                Shown::Buttons(covers) => covers.scroll.thaw(),
                Shown::Lines(_) => {}
            }
        }
        self.busy.set(false);
        if self.selected() != was {
            Self::run(&self.selection_changed);
        }
    }

    fn selected(&self) -> Option<String> {
        match self.shown() {
            Shown::Lines(lines) => lines.selected(),
            _ => Some(self.rows.borrow().get(self.selected_index()?)?.key.clone()),
        }
    }

    /// Takes away the table's columns, which wxDragon has no call for.
    fn clear_columns(control: DataViewListCtrl) {
        let handle = control.handle_ptr();
        if !handle.is_null() {
            // SAFETY: a live data view, which is what the call takes.
            unsafe { wxdragon::ffi::wxd_DataViewCtrl_ClearColumns(handle) };
        }
    }
}

impl List {
    /// `large` gives it a heading, for a page that has no other.
    pub fn new(parent: &Panel, name: &str, large: bool) -> Self {
        let panel = Panel::builder(parent).build();
        let control = |part: &Part, style| {
            let control = ListCtrl::builder(&part.panel)
                .with_style(style | ListCtrlStyle::SingleSel)
                .build();
            part.finish(&control);
            control
        };
        let lines = Part::new(&panel, name, large);
        let quiet = QuietList::new(&lines.panel, name);
        lines.finish(&quiet);
        let table = Part::new(&panel, name, large);
        let cells = if platform::DATA_VIEWS {
            let cells = DataViewListCtrl::builder(&table.panel)
                .with_style(DataViewStyle::Single)
                .build();
            table.finish(&cells);
            Table::Data(cells)
        } else {
            Table::Report(control(&table, ListCtrlStyle::Report))
        };
        let covers = Part::new(&panel, name, large);
        let icons = if platform::DATA_VIEWS {
            let buttons = Covers::new(&covers.panel);
            buttons.set_name(name);
            covers.finish(&buttons.scroll);
            CoverView::Buttons(buttons)
        } else {
            let style = ListCtrlStyle::Icon | ListCtrlStyle::AutoArrange;
            CoverView::Icons(control(&covers, style))
        };
        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        for part in [&lines, &table, &covers] {
            sizer.add(&part.panel, 1, SizerFlag::Expand, 0);
        }
        panel.set_sizer(sizer, true);
        table.panel.show(false);
        covers.panel.show(false);
        let inner = Rc::new(Inner {
            look: RefCell::default(),
            lines: (lines, quiet),
            table: (table, cells),
            covers: (covers, icons),
            rows: RefCell::default(),
            pictures: RefCell::default(),
            small: Cell::new(false),
            sets: Cell::new(0),
            columns: Cell::new(0),
            name: RefCell::new(name.to_owned()),
            busy: Cell::new(false),
            note: Cell::new(false),
            typed: Cell::new(None),
            finding: RefCell::default(),
            menu_by_key: Cell::new(false),
            selection_changed: RefCell::default(),
            activate: RefCell::default(),
            context_menu: RefCell::default(),
            space: RefCell::default(),
            key: RefCell::default(),
            loader: RefCell::default(),
        });
        let lists = [
            match inner.table.1 {
                Table::Report(control) => Some(control),
                Table::Data(_) => None,
            },
            match inner.covers.1 {
                CoverView::Icons(control) => Some(control),
                CoverView::Buttons(_) => None,
            },
        ];
        for control in lists.into_iter().flatten() {
            let weak = Rc::downgrade(&inner);
            control.on_item_selected(move |_| {
                if let Some(list) = weak.upgrade().filter(|list| !list.busy.get()) {
                    Inner::run(&list.selection_changed);
                }
            });
            let weak = Rc::downgrade(&inner);
            control.on_item_activated(move |_| {
                if let Some(list) = weak.upgrade() {
                    Inner::run(&list.activate);
                }
            });
            let weak = Rc::downgrade(&inner);
            control.on_item_right_click(move |_| {
                if let Some(list) = weak.upgrade() {
                    list.menu_by_key.set(false);
                    Inner::run(&list.context_menu);
                }
            });
        }
        if let Table::Data(control) = inner.table.1 {
            let weak = Rc::downgrade(&inner);
            // Here it comes for the app's changes too.
            control.on_selection_changed(move |_| {
                if let Some(list) = weak.upgrade().filter(|list| !list.busy.get()) {
                    Inner::run(&list.selection_changed);
                }
            });
            let weak = Rc::downgrade(&inner);
            control.on_item_activated(move |_| {
                if let Some(list) = weak.upgrade() {
                    Inner::run(&list.activate);
                }
            });
            let weak = Rc::downgrade(&inner);
            control.on_item_context_menu(move |_| {
                if let Some(list) = weak.upgrade() {
                    list.menu_by_key.set(false);
                    Inner::run(&list.context_menu);
                }
            });
        }
        if let CoverView::Buttons(covers) = &inner.covers.1 {
            let weak = Rc::downgrade(&inner);
            covers.on(move |did| {
                let Some(list) = weak.upgrade() else { return };
                match did {
                    Did::Focus if !list.busy.get() => Inner::run(&list.selection_changed),
                    Did::Focus => {}
                    Did::Click => Inner::run(&list.activate),
                    Did::Menu => {
                        list.menu_by_key.set(false);
                        Inner::run(&list.context_menu);
                    }
                }
            });
        }
        for part in [&inner.table.0, &inner.covers.0] {
            let weak = Rc::downgrade(&inner);
            part.panel.on_char_hook(move |event| {
                let done = weak.upgrade().is_some_and(|list| list.pressed(&event));
                event.skip(!done);
            });
        }
        Self { panel, inner }
    }

    /// Runs `act` when the user goes to another row, or the one they're on is replaced.
    pub fn on_selection_changed(&self, act: impl Fn() + 'static) {
        let act: Rc<dyn Fn()> = Rc::new(act);
        self.inner.selection_changed.replace(Some(Rc::clone(&act)));
        self.inner.lines.1.on_selection_changed(move || act());
    }

    pub fn on_activate(&self, act: impl Fn() + 'static) {
        let act: Rc<dyn Fn()> = Rc::new(act);
        self.inner.activate.replace(Some(Rc::clone(&act)));
        self.inner.lines.1.on_activate(move || act());
    }

    pub fn on_context_menu(&self, act: impl Fn() + 'static) {
        let act: Rc<dyn Fn()> = Rc::new(act);
        self.inner.context_menu.replace(Some(Rc::clone(&act)));
        self.inner.lines.1.on_context_menu(move || act());
    }

    pub fn on_space(&self, act: impl Fn() + 'static) {
        let act: Rc<dyn Fn()> = Rc::new(act);
        self.inner.space.replace(Some(Rc::clone(&act)));
        self.inner.lines.1.on_space(move || act());
    }

    /// Shows `hook` each key first. It gives whether it did something with it.
    pub fn on_key_down(&self, hook: impl Fn(&WindowEventData) -> bool + 'static) {
        let hook: KeyHook = Rc::new(hook);
        self.inner.key.replace(Some(Rc::clone(&hook)));
        self.inner.lines.1.on_key_down(move |event| hook(event));
    }

    /// Gives the rows their pictures, from `app`.
    pub fn show_pictures(&self, app: &Rc<App>) {
        let weak = Rc::downgrade(app);
        let load = move |image: &str, side: u32, show: Show| {
            if let Some(app) = weak.upgrade() {
                app.cover(Some(image), side, show);
            }
        };
        self.inner.loader.replace(Some(Rc::new(load)));
    }

    fn set_look(&self, look: Look) {
        let inner = &self.inner;
        if *inner.look.borrow() == look {
            return;
        }
        let focused = self.has_focus();
        let old = inner.look.replace(look.clone());
        inner.busy.set(true);
        inner.rows.borrow_mut().clear();
        match inner.table.1 {
            Table::Report(control) => {
                control.delete_all_items();
            }
            Table::Data(control) => control.delete_all_items(),
        }
        match &inner.covers.1 {
            CoverView::Icons(control) => {
                control.delete_all_items();
            }
            CoverView::Buttons(covers) => covers.update(&[], false, None),
        }
        inner.lines.1.update_labelled(Vec::new(), Select::Start);
        let width = |i: usize| self.panel.from_dip_int(if i == 0 { 300 } else { 150 });
        match look {
            Look::Table(headings) => match inner.table.1 {
                Table::Report(table) => {
                    table.clear_all();
                    for (i, heading) in headings.iter().enumerate() {
                        table.insert_column(i as i64, heading, ListColumnFormat::Left, width(i));
                    }
                }
                Table::Data(table) => {
                    Inner::clear_columns(table);
                    for (i, heading) in headings.iter().enumerate() {
                        let (left, resizable) =
                            (DataViewAlign::Left, DataViewColumnFlags::Resizable);
                        table.append_text_column(heading, i, left, width(i), resizable);
                    }
                    inner.columns.set(headings.len());
                    // Unlike wxWidgets' list view, it doesn't take the name of its label.
                    platform::name(&table, &inner.name.borrow(), false);
                }
            },
            Look::Covers | Look::Lines => {}
        }
        inner.without_small();
        inner.clear_pictures();
        inner.busy.set(false);
        if std::mem::discriminant(&old) == std::mem::discriminant(&*inner.look.borrow()) {
            return;
        }
        // The focus moves before what it was on goes.
        let part = inner.part().panel;
        part.show(true);
        self.panel.layout();
        if focused {
            inner.set_focus();
        }
        for other in [&inner.table.0, &inner.covers.0] {
            other
                .panel
                .show(other.panel.handle_ptr() == part.handle_ptr());
        }
        let lines = &inner.lines.0.panel;
        lines.show(lines.handle_ptr() == part.handle_ptr());
        self.panel.layout();
    }

    /// Replaces the rows, to look like `look`. The user stays on theirs with [`Select::Keep`].
    pub fn update(&self, look: Look, rows: Vec<Row>, select: Select<String>) {
        // Another look starts without rows, so what to keep has to be known before.
        let select = match (select, self.selected()) {
            (Select::Keep, Some(key)) if look != *self.inner.look.borrow() => Select::Key(key),
            (select, _) => select,
        };
        self.set_look(look);
        self.inner.note.set(false);
        self.inner.update(rows, &select);
    }

    /// Shows `text` as the only row, in place of the rows until they come: someone on the list
    /// hears it, and it isn't mistaken for an empty list. It's no row to act on.
    pub fn show_note(&self, text: &str) {
        let row = Row {
            label: text.to_owned(),
            cells: vec![text.to_owned()],
            ..Row::default()
        };
        self.set_look(Look::Lines);
        self.inner.note.set(true);
        self.inner.update(vec![row], &Select::Start);
    }

    pub fn set_name(&self, name: &str) {
        let inner = &self.inner;
        let label = name.replace('&', "&&");
        for part in [&inner.lines.0, &inner.table.0, &inner.covers.0] {
            if part.label.get_label() != label {
                part.label.set_label(&label);
                part.panel.layout();
            }
        }
        inner.lines.1.set_name(name);
        inner.name.replace(name.to_owned());
        if let Table::Data(table) = inner.table.1 {
            platform::name(&table, name, false);
        }
        if let CoverView::Buttons(covers) = &inner.covers.1 {
            covers.set_name(name);
        }
    }

    pub fn selected(&self) -> Option<String> {
        self.inner.selected().filter(|_| !self.inner.note.get())
    }

    pub fn selected_index(&self) -> Option<usize> {
        self.inner
            .selected_index()
            .filter(|_| !self.inner.note.get())
    }

    /// Goes to the row with `key`, if it's there.
    pub fn select(&self, key: &String) {
        let inner = &self.inner;
        if let Shown::Lines(lines) = inner.shown() {
            return lines.select(Some(key));
        }
        let index = inner.rows.borrow().iter().position(|r| r.key == *key);
        if let Some(index) = index {
            inner.busy.set(true);
            inner.select_index(index);
            inner.busy.set(false);
        }
    }

    pub fn len(&self) -> usize {
        if self.inner.note.get() {
            return 0;
        }
        match self.inner.shown() {
            Shown::Lines(lines) => lines.len(),
            _ => self.inner.rows.borrow().len(),
        }
    }

    pub fn has_focus(&self) -> bool {
        platform::has_focus_within(self.panel.get_handle())
    }

    pub fn set_focus(&self) {
        self.inner.set_focus();
    }

    /// Shows `menu` by the row the user is on, or at the mouse if it was asked for with it.
    pub fn popup_menu(&self, menu: &mut Menu) {
        let by_key = self.inner.menu_by_key.get();
        let index = self.selected_index().filter(|_| by_key);
        let corner = |control: &dyn WxWidget, corner: Option<Point>| {
            corner.map(|corner| control.client_to_screen(corner))
        };
        match self.inner.shown() {
            Shown::Lines(lines) => lines.popup_menu(menu),
            Shown::List(control) => {
                let place = index.and_then(|index| platform::row_corner(&control, index));
                control.popup_menu(menu, corner(&control, place));
            }
            Shown::Data(control) => {
                let place = index.and_then(|index| platform::row_corner(&control, index));
                control.popup_menu(menu, corner(&control, place));
            }
            Shown::Buttons(covers) => {
                let place = covers.menu_place().filter(|_| by_key);
                covers.scroll.popup_menu(menu, place);
            }
        };
    }
}
