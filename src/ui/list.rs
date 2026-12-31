//! A list that looks like what's in it: a table of tracks, covers, or plain lines.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use quiet_list::{QuietList, Select};
use wxdragon::prelude::*;
use wxdragon::widgets::list_ctrl::image_list_type;

use super::pictures::blank;
use crate::platform;

/// How wide covers are, in unscaled pixels.
const COVER: i32 = 112;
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

struct Inner {
    look: RefCell<Look>,
    lines: (Part, QuietList<String>),
    table: (Part, ListCtrl),
    covers: (Part, ListCtrl),
    /// What the table or the covers show. The lines keep their own.
    rows: RefCell<Vec<Row>>,
    /// Where each picture is among those the covers have.
    pictures: RefCell<HashMap<String, i32>>,
    /// Counts the sets of pictures, so that one on its way doesn't end up in another.
    sets: Cell<u64>,
    /// While the app changes the rows rather than the user.
    busy: Cell<bool>,
    typed: Cell<Option<Instant>>,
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

    /// The control that shows the rows, unless it's the lines.
    fn control(&self) -> Option<ListCtrl> {
        match &*self.look.borrow() {
            Look::Lines => None,
            Look::Table(_) => Some(self.table.1),
            Look::Covers => Some(self.covers.1),
        }
    }

    fn selected_index(&self) -> Option<usize> {
        match self.control() {
            Some(control) => usize::try_from(control.get_first_selected_item()).ok(),
            None => self.lines.1.selected_index(),
        }
    }

    fn select_index(&self, index: usize) {
        if let Some(control) = self.control()
            && self.selected_index() != Some(index)
        {
            let state = ListItemState::Selected | ListItemState::Focused;
            control.set_item_state(index as i64, state, state);
            control.ensure_visible(index as i64);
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
        match self.control() {
            Some(control) => control.set_focus(),
            None => self.lines.1.set_focus(),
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
        false
    }

    /// Starts the covers' pictures anew, with only the one for those without.
    fn clear_pictures(&self) {
        let control = self.covers.1;
        let side = control.from_dip_int(COVER);
        let pictures = ImageList::new(side, side, false, 1);
        pictures.add_bitmap(&blank(side as u32));
        control.set_image_list(pictures, image_list_type::NORMAL);
        self.pictures.borrow_mut().clear();
        self.sets.set(self.sets.get() + 1);
        let apart = (control.from_dip_int(APART.0), control.from_dip_int(APART.1));
        platform::space_icons(&control, Size::new(side + apart.0, side + apart.1));
    }

    /// Has the picture of row `index` shown, once it's there.
    fn ask_picture(self: &Rc<Self>, index: usize) {
        let control = self.covers.1;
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
            let control = list.covers.1;
            let place = control
                .get_image_list(image_list_type::NORMAL)
                .map_or(-1, |pictures| pictures.add_bitmap(cover));
            if place < 0 {
                return;
            }
            list.pictures.borrow_mut().insert(name.clone(), place);
            // Only while they are the covers' rows.
            if *list.look.borrow() == Look::Covers {
                for (i, row) in list.rows.borrow().iter().enumerate() {
                    if row.image.as_ref() == Some(&name) {
                        control.set_item_image(i as i64, place);
                    }
                }
            }
        };
        load(&image, control.from_dip_int(COVER) as u32, Box::new(show));
    }

    /// Changes the control's rows into `rows`, touching only what differs: screen readers may
    /// read again whatever is put back.
    fn replace(self: &Rc<Self>, control: ListCtrl, rows: Vec<Row>) {
        let covers = *self.look.borrow() == Look::Covers;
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
                        control.insert_item(at, &row.label, Some(0));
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
                    control.insert_item(at, text, None);
                } else if old.and_then(|old| old.cells.get(column)) != Some(text) {
                    control.set_item_text_by_column(at, column as i32, text);
                }
            }
        }
    }

    fn update(self: &Rc<Self>, rows: Vec<Row>, select: &Select<String>) {
        let Some(control) = self.control() else {
            let rows = rows.into_iter().map(|r| (r.key, r.label)).collect();
            return self.lines.1.update_labelled(rows, select.clone());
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
        if *select != Select::Keep && *self.look.borrow() == Look::Covers {
            control.delete_all_items();
            self.rows.borrow_mut().clear();
            self.clear_pictures();
        }
        let more = rows.len() > self.rows.borrow().len() + 20;
        if more {
            control.freeze();
        }
        self.replace(control, rows);
        if !self.rows.borrow().is_empty() {
            self.select_index(to);
        }
        if more {
            control.thaw();
        }
        self.busy.set(false);
        if self.selected() != was {
            Self::run(&self.selection_changed);
        }
    }

    fn selected(&self) -> Option<String> {
        match self.control() {
            Some(_) => Some(self.rows.borrow().get(self.selected_index()?)?.key.clone()),
            None => self.lines.1.selected(),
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
        let cells = control(&table, ListCtrlStyle::Report);
        let covers = Part::new(&panel, name, large);
        let icons = control(&covers, ListCtrlStyle::Icon | ListCtrlStyle::AutoArrange);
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
            sets: Cell::new(0),
            busy: Cell::new(false),
            typed: Cell::new(None),
            menu_by_key: Cell::new(false),
            selection_changed: RefCell::default(),
            activate: RefCell::default(),
            context_menu: RefCell::default(),
            space: RefCell::default(),
            key: RefCell::default(),
            loader: RefCell::default(),
        });
        for (part, control) in [&inner.table, &inner.covers] {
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

    /// `load` gets a picture by name and width, and gives it to what it's called with.
    pub fn load_pictures_with(&self, load: impl Fn(&str, u32, Show) + 'static) {
        self.inner.loader.replace(Some(Rc::new(load)));
    }

    fn set_look(&self, look: Look) {
        // Lists that wxWidgets draws itself say nothing to screen readers.
        let look = if platform::LIST_VIEWS {
            look
        } else {
            Look::Lines
        };
        let inner = &self.inner;
        if *inner.look.borrow() == look {
            return;
        }
        let focused = self.has_focus();
        let old = inner.look.replace(look.clone());
        inner.busy.set(true);
        inner.rows.borrow_mut().clear();
        for (_, control) in [&inner.table, &inner.covers] {
            control.delete_all_items();
        }
        inner.lines.1.update_labelled(Vec::new(), Select::Start);
        match look {
            Look::Table(headings) => {
                let table = inner.table.1;
                table.clear_all();
                for (i, heading) in headings.iter().enumerate() {
                    let width = table.from_dip_int(if i == 0 { 300 } else { 150 });
                    table.insert_column(i as i64, heading, ListColumnFormat::Left, width);
                }
            }
            Look::Covers => inner.clear_pictures(),
            Look::Lines => {}
        }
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
        for (other, _) in [&inner.table, &inner.covers] {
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
        self.inner.update(rows, &select);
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
    }

    pub fn selected(&self) -> Option<String> {
        self.inner.selected()
    }

    pub fn selected_index(&self) -> Option<usize> {
        self.inner.selected_index()
    }

    /// Goes to the row with `key`, if it's there.
    pub fn select(&self, key: &String) {
        let inner = &self.inner;
        if inner.control().is_none() {
            return inner.lines.1.select(Some(key));
        }
        let index = inner.rows.borrow().iter().position(|r| r.key == *key);
        if let Some(index) = index {
            inner.busy.set(true);
            inner.select_index(index);
            inner.busy.set(false);
        }
    }

    pub fn len(&self) -> usize {
        match self.inner.control() {
            Some(_) => self.inner.rows.borrow().len(),
            None => self.inner.lines.1.len(),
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
        let Some(control) = self.inner.control() else {
            return self.inner.lines.1.popup_menu(menu);
        };
        let place = self
            .selected_index()
            .filter(|_| self.inner.menu_by_key.get())
            .and_then(|index| platform::row_corner(&control, index))
            .map(|corner| control.client_to_screen(corner));
        control.popup_menu(menu, place);
    }
}
