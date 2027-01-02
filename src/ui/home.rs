//! Pages of covers under headings: the start screen, with music to go on with and
//! recommendations, and others that show several kinds of things.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use wxdragon::prelude::*;
use wxdragon::widgets::button::ButtonBitmapPosition;
use wxdragon::widgets::scrolled_window::ScrollBarConfig;

use super::App;
use super::commands as id;
use super::group::{Move, tab};
use super::music::{MusicPage, Over, append_item_commands, keys, starts_with};
use super::pictures::{self, blank};
use crate::library::{self, Entry, Source};
use crate::platform;

/// How long the recommendations stay as they are when the user comes back.
const FRESH: Duration = Duration::from_secs(600);
/// Letters typed closer together than this look for a card with all of them.
const TYPING_PAUSE: Duration = Duration::from_secs(1);
/// How wide a cover is, and what's around it in the button, in unscaled pixels.
pub const COVER: i32 = 144;
pub const PADDING: i32 = 12;
/// How far a step of the scroll bar goes.
const SCROLL: i32 = 16;

const GOING_ON: usize = 0;
const DISCOVER: usize = 1;

/// Where in the app a page of shelves is.
pub type Which = fn(&MusicPage) -> &Home;

struct Card {
    entry: Entry,
    key: String,
    button: Button,
}

struct Shelf {
    panel: Panel,
    /// What the cards are in, to be laid out in as many columns as fit.
    grid: Panel,
    cards: Vec<Card>,
}

/// What came with one answer of the server.
struct Section {
    panel: Panel,
    shown: RefCell<Vec<library::Shelf>>,
    shelves: RefCell<Vec<Shelf>>,
}

pub struct Home {
    which: Which,
    pub panel: Panel,
    scroll: ScrolledWindow,
    content: Panel,
    /// Says why there's nothing, while there isn't.
    note: StaticText,
    sections: [Section; 2],
    /// The card the user is on, or was last.
    at: RefCell<Option<String>>,
    columns: Cell<i32>,
    typed: RefCell<(String, Option<Instant>)>,
    /// Counts readings, so a slow answer doesn't replace a newer one.
    readings: Cell<u64>,
    recommended: Cell<Option<Instant>>,
}

/// `text` in lines that fit, and whether some had to be left out.
fn wrap(fits: impl Fn(&str) -> bool, text: &str, lines: usize) -> (String, bool) {
    let mut done: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let longer = if line.is_empty() {
            word.to_owned()
        } else {
            format!("{line} {word}")
        };
        if fits(&longer) || line.is_empty() {
            line = longer;
        } else {
            done.push(std::mem::replace(&mut line, word.to_owned()));
        }
    }
    done.push(line);
    let mut cut = done.len() > lines;
    done.truncate(lines);
    let last = done.len() - 1;
    for (i, line) in done.iter_mut().enumerate() {
        if fits(line) && !(cut && i == last) {
            continue;
        }
        cut = true;
        while !line.is_empty() && !fits(&format!("{line}…")) {
            line.pop();
        }
        line.push('…');
    }
    (done.join("\n"), cut)
}

/// `picture` with room over it: buttons have it touch their edge.
fn lowered(picture: &Bitmap, by: u32) -> Bitmap {
    let (width, height) = (picture.get_width() as u32, picture.get_height() as u32);
    let mut data = vec![0; (width * by * 4) as usize];
    data.extend(picture.get_rgba_data().unwrap_or_default());
    Bitmap::from_rgba(&data, width, height + by).unwrap_or_else(|| picture.clone())
}

/// What a card says under its cover: `title` in up to two lines and `detail` in one, and
/// whether some had to be left out.
pub fn card_text(window: &impl WxWidget, title: &str, detail: &str) -> (String, bool) {
    let cover = window.from_dip_int(COVER);
    let dc = ClientDC::new(window);
    if let Some(font) = window.get_font() {
        dc.set_font(&font);
    }
    let fits = |line: &str| dc.get_text_extent(line).0 <= cover;
    let (mut text, mut cut) = wrap(fits, title, 2);
    if !detail.is_empty() {
        let (more, also_cut) = wrap(fits, detail, 1);
        text = format!("{text}\n{more}");
        cut |= also_cut;
    }
    (text, cut)
}

/// How big a card is, with room for three lines so that all are the same, and for a cover if
/// any of them is `pictured`.
pub fn card_size(window: &impl WxWidget, pictured: bool) -> Size {
    let (cover, padding) = (window.from_dip_int(COVER), window.from_dip_int(PADDING));
    let picture = if pictured { cover + padding } else { 0 };
    let dc = ClientDC::new(window);
    if let Some(font) = window.get_font() {
        dc.set_font(&font);
    }
    Size::new(
        cover + 2 * padding,
        picture + 3 * dc.get_char_height() + 2 * padding,
    )
}

/// Puts `cover` on a card.
pub fn show_cover(button: Button, cover: &Bitmap) {
    let padding = button.from_dip_int(PADDING) as u32;
    button.set_bitmap(&lowered(cover, padding), ButtonBitmapPosition::Top);
}

impl Card {
    /// `mixed` says what kind of thing it is, where there are several. `pictured` has room for
    /// a cover.
    fn new(
        parent: &Panel,
        (entry, key): (Entry, String),
        (mixed, pictured): (bool, bool),
        which: Which,
        app: &Rc<App>,
    ) -> Self {
        let (title, detail) = match &entry {
            Entry::Item(item) => {
                let mut detail = item.artist_names();
                if mixed || detail.is_empty() {
                    let kind = item.kind.word();
                    detail = if detail.is_empty() {
                        kind.into()
                    } else {
                        format!("{detail}, {kind}")
                    };
                }
                (item.title(), detail)
            }
            Entry::Link { .. } => (tr!("Show all").to_owned(), String::new()),
        };
        let (text, cut) = card_text(parent, &title, &detail);
        let size = card_size(parent, pictured);
        let button = Button::builder(parent)
            .with_label(&text.replace('&', "&&"))
            .with_size(size)
            .build();
        button.set_min_size(size);
        let show = move |cover: &Bitmap| show_cover(button, cover);
        let cover = parent.from_dip_int(COVER);
        if pictured {
            show(&blank(cover as u32));
        }
        if cut {
            let full = if detail.is_empty() {
                title
            } else {
                format!("{title}\n{detail}")
            };
            platform::name(&button, &full, false);
        }
        app.cover(
            entry.item().and_then(|i| i.image.as_deref()),
            cover as u32,
            show,
        );
        let chosen = {
            let weak = Rc::downgrade(app);
            let key = key.clone();
            move || {
                let app = weak.upgrade()?;
                which(&app.music).at.replace(Some(key.clone()));
                Some(app)
            }
        };
        let (focused, menu) = (chosen.clone(), chosen.clone());
        button.on_set_focus(move |event| {
            focused();
            event.skip(true);
        });
        button.on_click(move |_| {
            if let Some(app) = chosen() {
                app.open_or_play();
            }
        });
        button.on_mouse_right_up(move |_| {
            if let Some(app) = menu() {
                button.set_focus();
                app.card_menu(which(&app.music), None);
            }
        });
        Self { entry, key, button }
    }
}

impl Shelf {
    fn new(parent: &Panel, shelf: library::Shelf, which: Which, app: &Rc<App>) -> Self {
        let panel = Panel::builder(parent).build();
        let gap = panel.from_dip_int(PADDING);
        let heading = StaticText::builder(&panel)
            .with_label(&shelf.title.replace('&', "&&"))
            .build();
        if let Some(mut font) = panel.get_font() {
            font.set_point_size(font.get_point_size() * 3 / 2);
            font.make_bold();
            heading.set_font(&font);
        }
        let grid = Panel::builder(&panel).build();
        let count = shelf.entries.iter().filter(|e| e.item().is_some()).count();
        let title = shelf.title;
        platform::name(
            &grid,
            &trn!(count, "{title}, {n} item", "{title}, {n} items", title),
            true,
        );
        let mut kinds = shelf.entries.iter().filter_map(|e| Some(e.item()?.kind));
        let first = kinds.next();
        let mixed = kinds.any(|k| Some(k) != first);
        let has = |e: &Entry| e.item().is_some_and(|i| i.image.is_some());
        let pictured = pictures::shown() && shelf.entries.iter().any(has);
        let names = keys(&shelf.entries);
        let cards = shelf
            .entries
            .into_iter()
            .zip(names)
            // The same album is often on more than one shelf.
            .map(|(entry, key)| {
                let key = format!("{title}/{key}");
                Card::new(&grid, (entry, key), (mixed, pictured), which, app)
            })
            .collect();
        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        sizer.add(&heading, 0, SizerFlag::Expand | SizerFlag::All, gap);
        sizer.add(&grid, 0, SizerFlag::Expand, 0);
        panel.set_sizer(sizer, true);
        Self { panel, grid, cards }
    }

    fn arrange(&self, columns: i32) {
        let gap = self.grid.from_dip_int(PADDING / 2);
        let sizer = GridSizer::builder(0, columns)
            .with_gap(Size::new(gap, gap))
            .build();
        for card in &self.cards {
            sizer.add(&card.button, 0, SizerFlag::AlignLeft, 0);
        }
        self.grid.set_sizer(sizer, true);
    }
}

impl Home {
    pub fn new(parent: &Panel, which: Which) -> Self {
        let panel = Panel::builder(parent).build();
        let scroll = ScrolledWindow::builder(&panel)
            .with_style(ScrolledWindowStyle::VScroll)
            .build();
        let content = Panel::builder(&scroll).build();
        let note = StaticText::builder(&content).with_label("").build();
        let sections = [(); 2].map(|()| {
            let panel = Panel::builder(&content).build();
            panel.set_sizer(BoxSizer::builder(Orientation::Vertical).build(), true);
            Section {
                panel,
                shown: RefCell::default(),
                shelves: RefCell::default(),
            }
        });
        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        let gap = content.from_dip_int(PADDING);
        sizer.add(&note, 0, SizerFlag::Expand | SizerFlag::All, gap);
        for section in &sections {
            sizer.add(&section.panel, 0, SizerFlag::Expand, 0);
        }
        content.set_sizer(sizer, true);
        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        sizer.add(&scroll, 1, SizerFlag::Expand, 0);
        panel.set_sizer(sizer, true);
        Self {
            which,
            panel,
            scroll,
            content,
            note,
            sections,
            at: RefCell::default(),
            columns: Cell::new(0),
            typed: RefCell::default(),
            readings: Cell::new(0),
            recommended: Cell::new(None),
        }
    }

    pub fn bind(app: &Rc<App>, which: Which) {
        let home = which(&app.music);
        let weak = Rc::downgrade(app);
        home.scroll.on_size(move |event| {
            event.skip(true);
            if let Some(app) = weak.upgrade() {
                which(&app.music).arrange(false);
            }
        });
        let weak = Rc::downgrade(app);
        home.panel.on_char_hook(move |event| {
            let (Some(app), WindowEventData::Keyboard(key)) = (weak.upgrade(), &event) else {
                return;
            };
            event.skip(!app.home_key(which(&app.music), key));
        });
    }

    /// The buttons and their keys, in reading order.
    fn cards(&self) -> Vec<(String, Button)> {
        let mut cards = Vec::new();
        for section in &self.sections {
            for shelf in &*section.shelves.borrow() {
                cards.extend(shelf.cards.iter().map(|c| (c.key.clone(), c.button)));
            }
        }
        cards
    }

    fn index(&self, cards: &[(String, Button)]) -> Option<usize> {
        let at = self.at.borrow();
        cards.iter().position(|(key, _)| Some(key) == at.as_ref())
    }

    pub fn entry(&self) -> Option<Entry> {
        let at = self.at.borrow().clone()?;
        self.sections.iter().find_map(|section| {
            let shelves = section.shelves.borrow();
            let mut cards = shelves.iter().flat_map(|s| &s.cards);
            Some(cards.find(|c| c.key == at)?.entry.clone())
        })
    }

    pub fn has_focus(&self) -> bool {
        crate::platform::has_focus_within(self.panel.get_handle())
    }

    pub fn is_empty(&self) -> bool {
        self.cards().is_empty()
    }

    /// Goes to the card the user was on.
    pub fn set_focus(&self) {
        let cards = self.cards();
        match cards.get(self.index(&cards).unwrap_or(0)) {
            Some((_, button)) => button.set_focus(),
            None => self.scroll.set_focus(),
        }
    }

    /// Scrolls to the card the user is on, or to the start.
    fn reveal(&self) {
        let cards = self.cards();
        let Some(at) = self.index(&cards).filter(|at| *at > 0) else {
            return self.scroll.scroll_coords(0, 0);
        };
        let top = |window: &dyn WxWidget| window.client_to_screen(Point::new(0, 0)).y;
        let button = &cards[at].1;
        let (y, height) = (top(button) - top(&self.scroll), button.get_size().height);
        if y < 0 || y + height > self.scroll.get_client_size().height {
            let from_start = top(button) - top(&self.content);
            self.scroll.scroll_coords(0, from_start / SCROLL);
        }
    }

    /// The card the user is on, or was last.
    pub fn place(&self) -> Option<String> {
        self.at.borrow().clone()
    }

    pub fn set_place(&self, place: Option<String>) {
        self.at.replace(place);
    }

    /// The next time, starts at the first card.
    pub fn forget_place(&self) {
        self.at.take();
        self.scroll.scroll_coords(0, 0);
    }

    /// With nothing of an account in it.
    pub fn clear(&self) {
        self.readings.set(self.readings.get() + 1);
        self.recommended.set(None);
        self.at.take();
        for section in &self.sections {
            section.shown.take();
            for shelf in section.shelves.take() {
                shelf.panel.destroy();
            }
        }
        self.arrange(true);
    }

    pub fn fill(&self, at: usize, shelves: Vec<library::Shelf>, app: &Rc<App>) {
        let section = &self.sections[at];
        if *section.shown.borrow() == shelves {
            return;
        }
        let focused = crate::platform::has_focus_within(section.panel.get_handle());
        section.shown.replace(shelves.clone());
        self.panel.freeze();
        let new: Vec<Shelf> = shelves
            .into_iter()
            .map(|shelf| Shelf::new(&section.panel, shelf, self.which, app))
            .collect();
        if let Some(sizer) = section.panel.get_sizer() {
            for shelf in &new {
                sizer.add(&shelf.panel, 0, SizerFlag::Expand, 0);
            }
        }
        let old = section.shelves.replace(new);
        // Before the button the focus is on goes.
        if focused {
            self.set_focus();
        }
        for shelf in old {
            shelf.panel.destroy();
        }
        self.arrange(true);
        self.reveal();
        self.panel.thaw();
        // While frozen, the scroll bar isn't drawn.
        self.arrange(false);
    }

    /// Lays the cards out in the columns that fit. `anew` after they changed.
    fn arrange(&self, anew: bool) {
        self.fit(anew, false);
    }

    fn fit(&self, anew: bool, again: bool) {
        let width = self.scroll.get_client_size().width;
        let card = self.panel.from_dip_int(COVER + 2 * PADDING + PADDING / 2);
        let columns = (width / card).max(1);
        if self.columns.replace(columns) != columns || anew {
            for section in &self.sections {
                for shelf in &*section.shelves.borrow() {
                    shelf.arrange(columns);
                }
            }
        }
        let empty = self.cards().is_empty();
        if self.note.is_shown() != empty {
            self.note.show(empty);
        }
        let height = self.content.get_best_size().height;
        self.content.set_size(Size::new(width, height));
        self.content.layout();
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

    pub fn say_empty(&self, text: &str) {
        self.note.set_label(text);
        self.arrange(false);
        // Without cards, wxWidgets puts the focus on the first panel.
        let name = if self.note.is_shown() { text } else { "" };
        platform::name(&self.sections[0].panel, name, false);
    }

    /// The next card that starts with what's being typed.
    fn find(&self, letter: char) {
        let text = {
            let (text, at) = &mut *self.typed.borrow_mut();
            if at.is_none_or(|at| at.elapsed() > TYPING_PAUSE) {
                text.clear();
            }
            text.extend(letter.to_lowercase());
            *at = Some(Instant::now());
            text.clone()
        };
        let cards = self.cards();
        if cards.is_empty() {
            return;
        }
        // One letter goes on to the next; more of them may still be this one.
        let from = self.index(&cards).unwrap_or(0) + usize::from(text.chars().count() == 1);
        let found = (0..cards.len())
            .map(|i| &cards[(from + i) % cards.len()])
            .find(|(_, button)| starts_with(&button.get_label(), &text));
        if let Some((_, button)) = found {
            button.set_focus();
        }
    }
}

impl App {
    /// A key on a card. Gives whether it did something.
    fn home_key(self: &Rc<Self>, home: &Home, key: &wxdragon::event::KeyboardEvent) -> bool {
        if let Some(forward) = tab(key) {
            self.leave_page(forward);
            return true;
        }
        if let Some(to) = Move::of(key) {
            let cards = home.cards();
            if let Some(at) = home.index(&cards) {
                let buttons: Vec<&dyn WxWidget> = cards.iter().map(|(_, b)| b as _).collect();
                to.go(at, &buttons);
            }
            return true;
        }
        let code = key.get_key_code().unwrap_or(0);
        if code == WXK_WINDOWS_MENU || (code == WXK_F10 && key.shift_down()) {
            self.card_menu(home, Some(()));
            return true;
        }
        if key.control_down() || key.alt_down() || key.shift_down() {
            return false;
        }
        if code == WXK_BACK {
            self.go_back();
            return true;
        }
        let letter = u32::try_from(code).ok().and_then(char::from_u32);
        let Some(letter) = letter.filter(char::is_ascii_alphanumeric) else {
            return false;
        };
        home.find(letter);
        true
    }

    /// What can be done with the card the user is on: under it, or at the mouse.
    fn card_menu(self: &Rc<Self>, home: &Home, by_key: Option<()>) {
        let Some(entry) = home.entry() else { return };
        let mut menu = Menu::builder().build();
        if entry.item().is_none_or(|item| item.kind.opens()) {
            menu.append(id::OPEN, &menu!("&Open\tEnter"), "", ItemKind::Normal);
        }
        if let Some(item) = entry.item() {
            append_item_commands(&menu, item, Over::Music(&Source::Home, false));
        }
        let cards = home.cards();
        let button = home.index(&cards).map(|i| cards[i].1);
        let place = by_key.and(button).map(|button| {
            let size = button.get_size();
            button.client_to_screen(Point::new(size.width / 4, size.height / 2))
        });
        home.panel.popup_menu(&mut menu, place);
    }

    /// Reads what's on the start screen: always the music to go on with, which changes as the
    /// user listens, and the recommendations if they're old or `all` is asked for.
    pub fn refresh_home(self: &Rc<Self>, all: bool) {
        let home = &self.music.home;
        let Some(client) = self.client() else {
            return home.say_empty(tr!("Not connected"));
        };
        home.say_empty(tr!("Loading…"));
        let reading = home.readings.get() + 1;
        home.readings.set(reading);
        let going_on = client.clone();
        self.work(
            async move { library::going_on(&going_on).await },
            move |app, shelves| {
                if app.music.home.readings.get() != reading {
                    return;
                }
                match shelves {
                    Ok(shelves) => app.fill_home(GOING_ON, shelves),
                    Err(e) => tracing::warn!("cannot read the music to go on with: {e}"),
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
            async move { library::discover(&client, false).await },
            move |app, shelves| match shelves {
                // Read again only when they're old, so an answer from before is as good.
                Ok(shelves) if app.is_connected() => {
                    app.fill_home(DISCOVER, shelves);
                    let nothing = tr!("Nothing here yet. Your library is on the left.");
                    app.music.home.say_empty(nothing);
                }
                Ok(_) => {}
                Err(e) => {
                    app.music.home.recommended.set(None);
                    tracing::warn!("cannot read the recommendations: {e}");
                }
            },
        );
    }

    fn fill_home(self: &Rc<Self>, at: usize, shelves: Vec<library::Shelf>) {
        self.music.home.fill(at, shelves, self);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_names_go_over_lines_and_end_in_dots() {
        let to = |width| move |line: &str| line.chars().count() <= width;
        assert_eq!(
            wrap(to(20), "Kind of Blue", 2),
            ("Kind of Blue".into(), false)
        );
        assert_eq!(
            wrap(to(8), "Kind of Blue", 2),
            ("Kind of\nBlue".into(), false)
        );
        assert_eq!(
            wrap(to(8), "One Two Three Four", 2),
            ("One Two\nThree…".into(), true)
        );
        assert_eq!(wrap(to(6), "Incomprehensible", 2), ("Incom…".into(), true));
    }
}
