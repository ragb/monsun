//! The top of the page of an artist, album, playlist or podcast: its picture and name, what can be
//! done with it, and an artist's tabs. What's in it comes below.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use serde_json::{Value, json};
use wxdragon::prelude::*;
use wxdragon::widgets::button::ButtonBitmapPosition;

use super::App;
use super::commands as id;
use super::group::Move;
use super::music::{Open, Over, append_item_commands};
use super::pictures::{self, Icon, blank, icon};
use crate::i18n::Marked;
use crate::library::{Listing, Source};
use crate::model::{Item, MediaType};
use crate::platform;

/// How wide the cover is, in unscaled pixels.
const COVER: i32 = 180;
/// How high the page has to be for the cover to leave room for the rows, in unscaled pixels.
const ROOM: i32 = 440;

/// What an artist's tabs are called, and what they show.
type Tab = (Marked, fn(Box<Item>) -> Source);
const TABS: [Tab; 4] = [
    (mark!("Albums"), Source::Inside),
    (mark!("Top tracks"), Source::TopTracks),
    (mark!("All tracks"), Source::ArtistTracks),
    (mark!("Similar artists"), Source::SimilarArtists),
];

pub struct About {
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
    tabs: Notebook,
    /// While the app changes the tab rather than the user.
    quiet: Cell<bool>,
    item: RefCell<Option<Item>>,
}

impl About {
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

        // Only the tabs: what they show is the page's list, right under them.
        let tabs = Notebook::builder(&panel).build();
        for (name, _) in TABS {
            tabs.add_page(&Panel::builder(&tabs).build(), name.text(), false, None);
        }
        tabs.set_min_size(Size::new(-1, panel.from_dip_int(28)));
        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        sizer.add_sizer(&top, 0, SizerFlag::Expand | SizerFlag::All, gap);
        let sides = SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right;
        sizer.add(&tabs, 0, sides, gap);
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
            tabs,
            quiet: Cell::new(false),
            item: RefCell::default(),
        }
    }

    pub fn bind(app: &Rc<App>) {
        let page = &app.music.about;
        let on = |act: fn(&Rc<App>)| {
            let weak = Rc::downgrade(app);
            move || {
                if let Some(app) = weak.upgrade() {
                    act(&app);
                }
            }
        };
        let act = on(|app| app.play_about(false));
        page.play.on_click(move |_| act());
        let act = on(|app| app.play_about(true));
        page.shuffle.on_click(move |_| act());
        let act = on(|app| app.command(id::FAVORITE));
        page.favorite.on_toggle(move |_| act());
        let act = on(App::about_menu);
        page.more.on_click(move |_| act());
        let act = on(App::open_tab);
        page.tabs.on_page_changed(move |_| act());

        let weak = Rc::downgrade(app);
        app.music.panel.on_size(move |event| {
            if let Some(app) = weak.upgrade() {
                app.music.about.fit(app.music.panel.get_size().height);
            }
            event.skip(true);
        });

        let weak = Rc::downgrade(app);
        page.panel.on_char_hook(move |event| {
            let (Some(app), WindowEventData::Keyboard(key)) = (weak.upgrade(), &event) else {
                return;
            };
            event.skip(!app.about_key(key));
        });
    }

    /// Leaves the cover out where there's none, and of a page of `height` where the rows need
    /// the room. Gives whether that changed.
    fn fit(&self, height: i32) -> bool {
        let pictured = pictures::shown() && self.image.borrow().is_some();
        let roomy = pictured && height >= self.panel.from_dip_int(ROOM);
        let changed = self.cover.is_shown() != roomy;
        if changed {
            self.cover.show(roomy);
            self.panel.layout();
        }
        changed
    }

    fn buttons(&self) -> [&dyn WxWidget; 4] {
        [&self.play, &self.shuffle, &self.favorite, &self.more]
    }

    /// Shows what `source` is about, if it has a page, with the tab it is. `listing` is what's in it.
    pub fn show(&self, source: &Source, listing: &Listing) {
        let Some(item) = source.about() else {
            self.item.take();
            return;
        };
        if !self.is_about(item) {
            self.at.set(0);
        }
        let label = |text: &str| text.replace('&', "&&");
        let artist = item.kind == MediaType::Artist;
        let mut about = vec![item.artist_names()];
        about.extend(item.year.map(|y| y.to_string()));
        let count = listing.entries.len();
        if !artist && listing.next.is_none() {
            about.push(if item.kind == MediaType::Podcast {
                trn!(count, "{n} episode", "{n} episodes")
            } else {
                trn!(count, "{n} track", "{n} tracks")
            });
        }
        about.retain(|part| !part.is_empty());
        if about.is_empty() {
            about.push(item.kind.word().to_owned());
        }
        let about = about.join(", ");
        if self.title.get_label() != label(&item.title()) {
            self.title.set_label(&label(&item.title()));
        }
        if self.about.get_label() != label(&about) {
            self.about.set_label(&label(&about));
        }
        platform::name(&self.panel, &format!("{}, {about}", item.title()), true);
        if self.favorite.get_value() != item.favorite {
            self.favorite.set_value(item.favorite);
        }
        self.item.replace(Some(item.clone()));
        self.tabs.show(artist);
        let boxed = Box::new(item.clone());
        let tab = TABS.iter().position(|(_, of)| of(boxed.clone()) == *source);
        if let Some(tab) = tab.filter(|_| artist)
            && self.tabs.selection() != tab as i32
        {
            self.quiet.set(true);
            self.tabs.set_selection(tab);
            self.quiet.set(false);
        }
        self.panel.layout();
    }

    /// Whether `item` is what it was already showing.
    pub fn is_about(&self, item: &Item) -> bool {
        (self.item.borrow().as_ref()).is_some_and(|before| before.uri == item.uri)
    }

    /// The item itself, while the user is here rather than on something in it.
    pub fn meant(&self) -> Option<Item> {
        self.item.borrow().clone().filter(|_| self.has_focus())
    }

    pub fn has_tabs(&self) -> bool {
        self.tabs.is_shown()
    }

    pub fn on_tabs(&self) -> bool {
        self.tabs.has_focus()
    }

    pub fn focus_tabs(&self) {
        self.tabs.set_focus();
    }

    pub fn has_focus(&self) -> bool {
        crate::platform::has_focus_within(self.panel.get_handle())
    }

    pub fn set_focus(&self) {
        self.buttons()[self.at.get()].set_focus();
    }
}

impl App {
    /// The picture comes after the page, which doesn't wait for it.
    pub fn load_about_picture(self: &Rc<Self>) {
        let page = &self.music.about;
        let image = page.item.borrow().as_ref().and_then(|i| i.image.clone());
        if *page.image.borrow() == image {
            return;
        }
        let side = page.panel.from_dip_int(COVER) as u32;
        page.cover.set_bitmap(&blank(side));
        platform::name_picture(&page.cover, None);
        page.image.replace(image.clone());
        // Whose picture it is, for screen readers: an artist's is a photo.
        let name = page.item.borrow().as_ref().map(|item| {
            if item.kind == MediaType::Artist {
                tr!("Photo, {name}", name = item.name)
            } else {
                tr!("Cover, {name}", name = item.name)
            }
        });
        if page.fit(self.music.panel.get_size().height) {
            self.music.panel.layout();
        }
        let weak = Rc::downgrade(self);
        self.cover(image.clone().as_deref(), side, move |cover| {
            let Some(app) = weak.upgrade() else { return };
            // The user may be somewhere else by now.
            if *app.music.about.image.borrow() == image {
                app.music.about.cover.set_bitmap(cover);
                platform::name_picture(&app.music.about.cover, name.as_deref());
            }
        });
    }

    fn play_about(self: &Rc<Self>, shuffled: bool) {
        let Some(item) = self.music.about.item.borrow().clone() else {
            return;
        };
        let on = self.with_queue(|q| q.shuffle).unwrap_or(false);
        // Before the music, so that it starts anywhere in it.
        if shuffled && !on {
            self.queue_command(
                "player_queues/shuffle",
                json!({ "shuffle_enabled": true }),
                tr!("Cannot shuffle"),
            );
        }
        self.play_media(&item, None, Value::Null, &item.name);
    }

    fn about_menu(self: &Rc<Self>) {
        let page = &self.music.about;
        let Some(item) = page.item.borrow().clone() else {
            return;
        };
        let mut menu = Menu::builder().build();
        append_item_commands(&menu, &item, Over::Music(&Source::Home, false));
        let under = Point::new(0, page.more.get_size().height);
        let place = page.more.client_to_screen(under);
        page.panel.popup_menu(&mut menu, Some(place));
    }

    /// Shows what the tab the user went to has, in place of the other one.
    fn open_tab(self: &Rc<Self>) {
        let page = &self.music.about;
        let artist = page.item.borrow().clone();
        let tab = usize::try_from(page.tabs.selection()).unwrap_or(0);
        let (false, Some(artist), Some((_, of))) = (page.quiet.get(), artist, TABS.get(tab)) else {
            return;
        };
        let title = artist.title();
        self.open(of(Box::new(artist)), &title, Open::Instead);
    }

    /// A key on the buttons or tabs. Gives whether it did something.
    fn about_key(self: &Rc<Self>, key: &wxdragon::event::KeyboardEvent) -> bool {
        let page = &self.music.about;
        let code = key.get_key_code().unwrap_or(0);
        let plain = !key.control_down() && !key.alt_down() && !key.shift_down();
        if self.page_tab(key) {
            return true;
        }
        if code == WXK_WINDOWS_MENU || (code == WXK_F10 && key.shift_down()) {
            self.about_menu();
        } else if plain && code == WXK_BACK {
            self.go_back();
        } else if page.on_tabs() {
            return false;
        } else {
            match Move::of(key) {
                Some(Move::Down) => self.music.list.set_focus(),
                Some(to) => {
                    let buttons = page.buttons();
                    let at = buttons.iter().position(|b| b.has_focus());
                    page.at.set(to.go(at.unwrap_or(0), &buttons));
                }
                None => return false,
            }
        }
        true
    }
}
