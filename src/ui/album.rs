//! An album: its cover and name, what can be done with it, and its tracks in a table.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use serde_json::{Value, json};
use wxdragon::prelude::*;
use wxdragon::widgets::button::ButtonBitmapPosition;

use super::App;
use super::commands as id;
use super::group::{Move, tab};
use super::music::{Over, append_item_commands, keys};
use super::pictures::{Icon, blank, icon};
use crate::library::{Entry, Source};
use crate::model::{Item, duration};
use crate::platform;

/// How wide the cover is, in unscaled pixels.
const COVER: i32 = 180;

pub struct AlbumPage {
    pub panel: Panel,
    cover: StaticBitmap,
    /// The picture that's shown or on its way.
    image: RefCell<Option<String>>,
    title: StaticText,
    about: StaticText,
    play: Button,
    shuffle: Button,
    favorite: ToggleButton,
    more: Button,
    /// The button the user is on, or was last.
    at: Cell<usize>,
    pub tracks: ListCtrl,
    rows: RefCell<Vec<[String; 4]>>,
    keys: RefCell<Vec<String>>,
    item: RefCell<Option<Item>>,
}

fn row(item: &Item) -> [String; 4] {
    let number = match (item.disc_number, item.track_number) {
        (Some(disc), Some(track)) if disc > 1 => format!("{disc}-{track}"),
        (_, Some(track)) => track.to_string(),
        _ => String::new(),
    };
    let mut title = item.title();
    if !item.available {
        title = format!("{title}, {}", tr!("unavailable"));
    }
    let length = item.seconds.map(duration).unwrap_or_default();
    [title, number, item.artist_names(), length]
}

impl AlbumPage {
    pub fn new(parent: &Panel) -> Self {
        let panel = Panel::builder(parent).build();
        let gap = panel.from_dip_int(8);
        let side = panel.from_dip_int(COVER);
        let cover = StaticBitmap::builder(&panel)
            .with_bitmap(Some(blank(side as u32)))
            .with_size(Size::new(side, side))
            .build();
        let text = |size: fn(i32) -> i32, bold: bool| {
            let text = StaticText::builder(&panel).with_label("").build();
            if let Some(mut font) = panel.get_font() {
                font.set_point_size(size(font.get_point_size()));
                if bold {
                    font.make_bold();
                }
                text.set_font(&font);
            }
            text
        };
        let title = text(|size| size * 2, true);
        let about = text(|size| size * 5 / 4, false);

        let actions = Panel::builder(&panel).build();
        let row = BoxSizer::builder(Orientation::Horizontal).build();
        let button = |text: &str, glyph| {
            let button = Button::builder(&actions).with_label(text).build();
            if let Some(icon) = icon(&actions, glyph) {
                button.set_bitmap(&icon, ButtonBitmapPosition::Left);
            }
            button
        };
        let play = button(tr!("Play"), Icon::Play);
        let shuffle = button(tr!("Shuffle"), Icon::Shuffle);
        let favorite = ToggleButton::builder(&actions)
            .with_label(tr!("Favorite"))
            .build();
        let more = button(tr!("More"), Icon::More);
        let around = SizerFlag::Expand | SizerFlag::Right;
        row.add(&play, 0, around, gap);
        row.add(&shuffle, 0, around, gap);
        row.add(&favorite, 0, around, gap);
        row.add(&more, 0, around, gap);
        actions.set_sizer(row, true);

        let words = BoxSizer::builder(Orientation::Vertical).build();
        words.add(&title, 0, SizerFlag::Expand | SizerFlag::Bottom, gap);
        words.add(&about, 0, SizerFlag::Expand | SizerFlag::Bottom, gap * 2);
        words.add(&actions, 0, SizerFlag::Expand, 0);
        let top = BoxSizer::builder(Orientation::Horizontal).build();
        top.add(&cover, 0, SizerFlag::Right, gap * 2);
        top.add_sizer(&words, 1, SizerFlag::AlignCenterVertical, 0);

        let label = StaticText::builder(&panel)
            .with_label(tr!("Tracks"))
            .build();
        let tracks = ListCtrl::builder(&panel)
            .with_style(ListCtrlStyle::Report | ListCtrlStyle::SingleSel)
            .build();
        // The title first: it's what screen readers start with and typing looks for.
        for (i, (name, width)) in [
            (tr!("Title"), 260),
            (tr!("Number"), 70),
            (tr!("Artist"), 180),
            (tr!("Length"), 80),
        ]
        .into_iter()
        .enumerate()
        {
            let width = panel.from_dip_int(width);
            tracks.insert_column(i as i64, name, ListColumnFormat::Left, width);
        }
        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        sizer.add_sizer(&top, 0, SizerFlag::Expand | SizerFlag::All, gap);
        let sides = SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right;
        sizer.add(&label, 0, sides, gap);
        sizer.add(&tracks, 1, SizerFlag::Expand | SizerFlag::All, gap);
        panel.set_sizer(sizer, true);
        Self {
            panel,
            cover,
            image: RefCell::default(),
            title,
            about,
            play,
            shuffle,
            favorite,
            more,
            at: Cell::new(0),
            tracks,
            rows: RefCell::default(),
            keys: RefCell::default(),
            item: RefCell::default(),
        }
    }

    pub fn bind(app: &Rc<App>) {
        let page = &app.music.album;
        let on = |act: fn(&Rc<App>)| {
            let weak = Rc::downgrade(app);
            move || {
                if let Some(app) = weak.upgrade() {
                    act(&app);
                }
            }
        };
        let act = on(|app| app.play_album(false));
        page.play.on_click(move |_| act());
        let act = on(|app| app.play_album(true));
        page.shuffle.on_click(move |_| act());
        let act = on(|app| app.command(id::FAVORITE));
        page.favorite.on_toggle(move |_| act());
        let act = on(App::album_menu);
        page.more.on_click(move |_| act());
        let act = on(App::open_or_play);
        page.tracks.on_item_activated(move |_| act());
        let act = on(|app| app.track_menu(false));
        page.tracks.on_item_right_click(move |_| act());
        let act = on(App::track_chosen);
        page.tracks.on_item_selected(move |_| act());

        let weak = Rc::downgrade(app);
        page.panel.on_char_hook(move |event| {
            let (Some(app), WindowEventData::Keyboard(key)) = (weak.upgrade(), &event) else {
                return;
            };
            event.skip(!app.album_key(key));
        });
    }

    fn buttons(&self) -> [&dyn WxWidget; 4] {
        [&self.play, &self.shuffle, &self.favorite, &self.more]
    }

    /// Shows `album` with its tracks. The user stays on the track they were on if it's `same`.
    pub fn show(&self, album: &Item, entries: &[Entry]) {
        let same = (self.item.borrow().as_ref()).is_some_and(|before| before.uri == album.uri);
        let label = |text: &str| text.replace('&', "&&");
        self.title.set_label(&label(&album.title()));
        let mut about = vec![album.artist_names()];
        about.extend(album.year.map(|y| y.to_string()));
        about.push(trn!(entries.len(), "{n} track", "{n} tracks"));
        about.retain(|part| !part.is_empty());
        let about = about.join(", ");
        self.about.set_label(&label(&about));
        platform::name(&self.panel, &format!("{}, {about}", album.title()), true);
        if self.favorite.get_value() != album.favorite {
            self.favorite.set_value(album.favorite);
        }
        self.item.replace(Some(album.clone()));
        if !same {
            self.at.set(0);
        }

        let rows: Vec<_> = entries
            .iter()
            .filter_map(|e| Some(row(e.item()?)))
            .collect();
        self.keys.replace(keys(entries));
        if *self.rows.borrow() != rows {
            let selected = if same { self.track() } else { None };
            self.tracks.delete_all_items();
            for (i, row) in rows.iter().enumerate() {
                let i = i64::from(self.tracks.insert_item(i as i64, &row[0], None));
                for (column, text) in row.iter().enumerate().skip(1) {
                    self.tracks.set_item_text_by_column(i, column as i32, text);
                }
            }
            self.rows.replace(rows);
            self.select(selected.unwrap_or(0));
        } else if !same {
            self.select(0);
        }
        self.panel.layout();
    }

    fn track(&self) -> Option<usize> {
        usize::try_from(self.tracks.get_first_selected_item()).ok()
    }

    fn select(&self, track: usize) {
        let state = ListItemState::Selected | ListItemState::Focused;
        self.tracks.set_item_state(track as i64, state, state);
        self.tracks.ensure_visible(track as i64);
    }

    /// Goes to the track with `key`, as when coming back to the album.
    pub fn select_key(&self, key: Option<&String>) {
        let track = key.and_then(|key| self.keys.borrow().iter().position(|k| k == key));
        if let Some(track) = track {
            self.select(track);
        }
    }

    /// The album itself, while the user is on its buttons rather than a track.
    pub fn meant(&self) -> Option<Item> {
        let on_buttons = self.buttons().iter().any(|b| b.has_focus());
        self.item.borrow().clone().filter(|_| on_buttons)
    }

    pub fn has_focus(&self) -> bool {
        crate::platform::has_focus_within(self.panel.get_handle())
    }

    pub fn set_focus(&self) {
        self.buttons()[self.at.get()].set_focus();
    }
}

impl App {
    /// The cover comes after the page, which doesn't wait for it.
    pub fn load_album_cover(self: &Rc<Self>) {
        let page = &self.music.album;
        let image = page.item.borrow().as_ref().and_then(|i| i.image.clone());
        if *page.image.borrow() == image {
            return;
        }
        let side = page.panel.from_dip_int(COVER) as u32;
        page.cover.set_bitmap(&blank(side));
        page.image.replace(image.clone());
        let weak = Rc::downgrade(self);
        self.cover(image.clone().as_deref(), side, move |cover| {
            let Some(app) = weak.upgrade() else { return };
            // The user may be in another one by now.
            if *app.music.album.image.borrow() == image {
                app.music.album.cover.set_bitmap(cover);
            }
        });
    }

    fn play_album(self: &Rc<Self>, shuffled: bool) {
        let Some(album) = self.music.album.item.borrow().clone() else {
            return;
        };
        let on = self.with_queue(|q| q.shuffle).unwrap_or(false);
        // Before the music, so that it starts anywhere in the album.
        if shuffled && !on {
            self.queue_command(
                "player_queues/shuffle",
                json!({ "shuffle_enabled": true }),
                tr!("Cannot shuffle"),
            );
        }
        self.play_media(&album, None, Value::Null, &album.name);
    }

    fn album_menu(self: &Rc<Self>) {
        let page = &self.music.album;
        let Some(album) = page.item.borrow().clone() else {
            return;
        };
        let mut menu = Menu::builder().build();
        append_item_commands(&menu, &album, Over::Music(&Source::Home, false));
        let under = Point::new(0, page.more.get_size().height);
        let place = page.more.client_to_screen(under);
        page.panel.popup_menu(&mut menu, Some(place));
    }

    fn track_menu(self: &Rc<Self>, by_key: bool) {
        let page = &self.music.album;
        let (Some(Entry::Item(track)), Some(album)) =
            (self.music.entry(), page.item.borrow().clone())
        else {
            return;
        };
        let mut menu = Menu::builder().build();
        let source = Source::Inside(Box::new(album));
        append_item_commands(&menu, &track, Over::Music(&source, false));
        let place = by_key.then(|| {
            let corner = page.panel.from_dip_int(24);
            page.tracks.client_to_screen(Point::new(corner, corner * 2))
        });
        page.panel.popup_menu(&mut menu, place);
    }

    /// The list behind the page knows which track is meant, for every command.
    fn track_chosen(self: &Rc<Self>) {
        let page = &self.music.album;
        let key = page
            .track()
            .and_then(|i| page.keys.borrow().get(i).cloned());
        self.music.list.select(key.as_ref());
        self.load_more();
    }

    /// A key on the album's page. Gives whether it did something.
    fn album_key(self: &Rc<Self>, key: &wxdragon::event::KeyboardEvent) -> bool {
        let page = &self.music.album;
        let code = key.get_key_code().unwrap_or(0);
        let plain = !key.control_down() && !key.alt_down() && !key.shift_down();
        let menu = code == WXK_WINDOWS_MENU || (code == WXK_F10 && key.shift_down());
        if plain && code == WXK_BACK {
            self.go_back();
            return true;
        }
        if page.tracks.has_focus() {
            match tab(key) {
                Some(true) => self.leave_page(true),
                Some(false) => page.set_focus(),
                None if menu => self.track_menu(true),
                None if plain && code == WXK_SPACE => self.command(id::PLAY_PAUSE),
                None => return false,
            }
            return true;
        }
        match tab(key) {
            Some(true) => page.tracks.set_focus(),
            Some(false) => self.leave_page(false),
            None if menu => self.album_menu(),
            None => match Move::of(key) {
                Some(Move::Down) => page.tracks.set_focus(),
                Some(to) => {
                    let buttons = page.buttons();
                    let at = buttons.iter().position(|b| b.has_focus());
                    page.at.set(to.go(at.unwrap_or(0), &buttons));
                }
                None => return false,
            },
        }
        true
    }
}
