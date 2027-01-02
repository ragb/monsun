//! Covers as buttons with pictures, like the start screen's, for a list where wxWidgets' icon
//! view isn't the system's own.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use wxdragon::prelude::*;
use wxdragon::widgets::scrolled_window::ScrollBarConfig;

use super::group::Move;
use super::home::{COVER, PADDING, card_size, card_text, show_cover};
use super::list::Row;
use super::pictures::blank;
use crate::platform;

/// How far a step of the scroll bar goes.
const SCROLL: i32 = 16;

/// What the user did on a cover.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Did {
    /// Went to it.
    Focus,
    Click,
    Menu,
}

type Show = Box<dyn FnOnce(&Bitmap)>;
type Tell = RefCell<Option<Rc<dyn Fn(Did)>>>;
type Loader = Rc<dyn Fn(&str, u32, Show)>;

/// A button, which shows the row at its place.
struct Card {
    button: Button,
    label: String,
    image: Option<String>,
}

pub struct Covers {
    pub scroll: ScrolledWindow,
    /// What the buttons are in, to be laid out in as many columns as fit.
    grid: Panel,
    cards: RefCell<Vec<Card>>,
    /// The cover the user is on, or was last.
    at: Cell<Option<usize>>,
    columns: Cell<i32>,
    did: Tell,
    me: Weak<Covers>,
}

/// A row's title, and the rest of its line under it.
fn title_and_detail(row: &Row) -> (&str, &str) {
    let title = row.cells.first().map_or(row.label.as_str(), String::as_str);
    let detail = (row.label.strip_prefix(title))
        .map(|rest| rest.trim_start_matches(", "))
        .unwrap_or_default();
    (title, detail)
}

impl Covers {
    pub fn new(parent: &Panel) -> Rc<Self> {
        let scroll = ScrolledWindow::builder(parent)
            .with_style(ScrolledWindowStyle::VScroll)
            .build();
        let grid = Panel::builder(&scroll).build();
        let covers = Rc::new_cyclic(|me| Self {
            scroll,
            grid,
            cards: RefCell::default(),
            at: Cell::new(None),
            columns: Cell::new(0),
            did: RefCell::default(),
            me: me.clone(),
        });
        let weak = Rc::downgrade(&covers);
        scroll.on_size(move |event| {
            event.skip(true);
            if let Some(covers) = weak.upgrade() {
                covers.fit(false, false);
            }
        });
        covers
    }

    /// Runs `act` with what the user did on a cover.
    pub fn on(&self, act: impl Fn(Did) + 'static) {
        self.did.replace(Some(Rc::new(act)));
    }

    fn tell(&self, did: Did) {
        let act = self.did.borrow().clone();
        if let Some(act) = act {
            act(did);
        }
    }

    /// Names the covers for screen readers, as a group.
    pub fn set_name(&self, name: &str) {
        platform::name(&self.grid, name, true);
    }

    pub fn len(&self) -> usize {
        self.cards.borrow().len()
    }

    pub fn selected(&self) -> Option<usize> {
        self.at.get().filter(|at| *at < self.len())
    }

    pub fn has_focus(&self) -> bool {
        platform::has_focus_within(self.scroll.get_handle())
    }

    fn button(&self, index: usize) -> Option<Button> {
        self.cards.borrow().get(index).map(|card| card.button)
    }

    /// Goes to cover `index`: with the focus, if it's on the covers.
    pub fn select(&self, index: usize) {
        self.at.set(Some(index));
        match self.button(index) {
            Some(button) if self.has_focus() => button.set_focus(),
            _ => self.reveal(),
        }
    }

    pub fn set_focus(&self) {
        match self.button(self.selected().unwrap_or(0)) {
            Some(button) => button.set_focus(),
            None => self.scroll.set_focus(),
        }
    }

    /// Where the menu of the cover the user is on goes, on the screen.
    pub fn menu_place(&self) -> Option<Point> {
        let button = self.button(self.selected()?)?;
        let size = button.get_size();
        Some(button.client_to_screen(Point::new(size.width / 4, size.height / 2)))
    }

    /// Shows `rows`, changing only the buttons that differ: the focus stays on its button, and
    /// screen readers don't read the others again. Without `keep`, the user starts over.
    /// `load` gets a picture by name and width.
    pub fn update(&self, rows: &[Row], keep: bool, load: Option<&Loader>) {
        let focused = self.has_focus();
        if !keep {
            self.at.set(None);
            self.scroll.scroll_coords(0, 0);
        }
        let side = self.grid.from_dip_int(COVER);
        let size = card_size(&self.grid, true);
        let count = rows.len();
        let mut changed = false;
        while self.len() > count {
            let card = self.cards.borrow_mut().pop();
            if let Some(card) = card {
                card.button.destroy();
                changed = true;
            }
        }
        for (index, row) in rows.iter().enumerate() {
            let (title, detail) = title_and_detail(row);
            let (text, _) = card_text(&self.grid, title, detail);
            let text = text.replace('&', "&&");
            let new = index >= self.len();
            if new {
                let button = Button::builder(&self.grid)
                    .with_label(&text)
                    .with_size(size)
                    .build();
                button.set_min_size(size);
                self.bind(button, index);
                self.cards.borrow_mut().push(Card {
                    button,
                    label: String::new(),
                    image: None,
                });
                changed = true;
            }
            let (button, label_changed, image_changed) = {
                let cards = self.cards.borrow();
                let card = &cards[index];
                (
                    card.button,
                    card.label != row.label,
                    new || card.image != row.image,
                )
            };
            if image_changed {
                show_cover(button, &blank(side as u32));
                if let (Some(image), Some(load)) = (&row.image, load) {
                    let (weak, image) = (self.me.clone(), image.clone());
                    let name = image.clone();
                    let show = move |cover: &Bitmap| {
                        let Some(covers) = weak.upgrade() else { return };
                        // Only if the button still shows the same.
                        let cards = covers.cards.borrow();
                        if let Some(card) = cards.get(index)
                            && card.button.handle_ptr() == button.handle_ptr()
                            && card.image.as_ref() == Some(&name)
                        {
                            show_cover(button, cover);
                        }
                    };
                    load(&image, side as u32, Box::new(show));
                }
            }
            if label_changed {
                if !new {
                    button.set_label(&text);
                }
                // All of it, even what's cut on the button.
                platform::name(&button, &row.label, false);
            }
            let mut cards = self.cards.borrow_mut();
            cards[index].label.clone_from(&row.label);
            cards[index].image.clone_from(&row.image);
        }
        if changed {
            self.fit(true, false);
        }
        if focused && !self.has_focus() {
            self.set_focus();
        }
    }

    fn bind(&self, button: Button, index: usize) {
        let weak = self.me.clone();
        button.on_set_focus(move |event| {
            if let Some(covers) = weak.upgrade() {
                covers.at.set(Some(index));
                covers.tell(Did::Focus);
            }
            event.skip(true);
        });
        let weak = self.me.clone();
        button.on_click(move |_| {
            if let Some(covers) = weak.upgrade() {
                covers.at.set(Some(index));
                covers.tell(Did::Click);
            }
        });
        let weak = self.me.clone();
        button.on_mouse_right_up(move |_| {
            if let Some(covers) = weak.upgrade() {
                button.set_focus();
                covers.at.set(Some(index));
                covers.tell(Did::Menu);
            }
        });
    }

    /// Goes from the cover the user is on as `to` says.
    pub fn go(&self, to: Move) {
        let buttons: Vec<Button> = self.cards.borrow().iter().map(|c| c.button).collect();
        let buttons: Vec<&dyn WxWidget> = buttons.iter().map(|b| b as _).collect();
        to.go(self.selected().unwrap_or(0), &buttons);
    }

    /// Scrolls to the cover the user is on, or to the start.
    fn reveal(&self) {
        let Some(button) = self.selected().and_then(|at| self.button(at)) else {
            return self.scroll.scroll_coords(0, 0);
        };
        let top = |window: &dyn WxWidget| window.client_to_screen(Point::new(0, 0)).y;
        let (y, height) = (top(&button) - top(&self.scroll), button.get_size().height);
        if y < 0 || y + height > self.scroll.get_client_size().height {
            let from_start = top(&button) - top(&self.grid);
            self.scroll.scroll_coords(0, from_start / SCROLL);
        }
    }

    /// Lays the covers out in the columns that fit. `anew` after they changed.
    fn fit(&self, anew: bool, again: bool) {
        let width = self.scroll.get_client_size().width;
        let gap = self.grid.from_dip_int(PADDING / 2);
        let card = card_size(&self.grid, true).width + gap;
        let columns = (width / card).max(1);
        if self.columns.replace(columns) != columns || anew {
            let sizer = GridSizer::builder(0, columns)
                .with_gap(Size::new(gap, gap))
                .build();
            for card in &*self.cards.borrow() {
                sizer.add(&card.button, 0, SizerFlag::AlignLeft, 0);
            }
            self.grid.set_sizer(sizer, true);
        }
        let height = self.grid.get_best_size().height;
        self.grid.set_size(Size::new(width, height));
        self.grid.layout();
        self.scroll.set_scrollbars(ScrollBarConfig {
            pixels_per_unit_x: 0,
            pixels_per_unit_y: SCROLL,
            no_units_x: 0,
            no_units_y: height / SCROLL + 1,
            x_pos: 0,
            y_pos: self.scroll.get_view_start().1,
            no_refresh: true,
        });
        // The scroll bar takes some of the width when it comes, and gives it back when it goes.
        if !again && self.scroll.get_client_size().width != width {
            self.fit(false, true);
        }
    }
}
