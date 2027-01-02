//! What the selected player plays and the usual controls, at the foot of the window.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Instant;

use exact_slider::ExactSlider;
use wxdragon::prelude::*;
use wxdragon::widgets::button::ButtonBitmapPosition;

use super::App;
use super::bar::{self, NowPlaying};
use super::commands as id;
use super::group::{Move, tab};
use super::pictures::{self, Icon, blank, icon};
use crate::model::{PlayState, Repeat};
use crate::platform;

/// How wide the cover is, in unscaled pixels.
const COVER: i32 = 56;

pub struct PlayerBar {
    pub panel: Panel,
    cover: StaticBitmap,
    image: RefCell<Option<String>>,
    /// What screen readers call the cover, once it's there.
    cover_name: RefCell<Option<String>>,
    /// Whether the cover is there, rather than on its way or none.
    covered: Cell<bool>,
    pub now: NowPlaying,
    previous: Button,
    play: Button,
    next: Button,
    shuffle: ToggleButton,
    repeat: Button,
    position: ExactSlider,
    volume: ExactSlider,
    player: Button,
    at: Cell<usize>,
    playing: Cell<Option<bool>>,
    length: Cell<f64>,
    volume_moved: Rc<Cell<Option<Instant>>>,
    /// The players in the menu that's open.
    players: RefCell<Vec<String>>,
}

impl PlayerBar {
    pub fn new(parent: &Panel) -> Self {
        let panel = Panel::builder(parent).build();
        platform::name(&panel, tr!("Player"), true);
        let gap = panel.from_dip_int(6);
        let side = panel.from_dip_int(COVER);
        let cover = StaticBitmap::builder(&panel)
            .with_bitmap(Some(blank(side as u32)))
            .with_size(Size::new(side, side))
            .build();
        cover.show(pictures::shown());
        let now = NowPlaying::new(&panel);
        let button = |text: &str, glyph| {
            let button = Button::builder(&panel).with_label(text).build();
            if let Some(icon) = icon(&panel, glyph) {
                button.set_bitmap(&icon, ButtonBitmapPosition::Left);
            }
            button
        };
        let previous = button(tr!("Previous"), Icon::Previous);
        let play = button(tr!("Play"), Icon::Play);
        // Room for the longer of its two words.
        let pause = button(tr!("Pause"), Icon::Pause);
        let widest = play.get_best_size().width.max(pause.get_best_size().width);
        play.set_min_size(Size::new(widest, -1));
        pause.destroy();
        let next = button(tr!("Next"), Icon::Next);
        let shuffle = ToggleButton::builder(&panel)
            .with_label(tr!("Shuffle"))
            .build();
        let repeat = button(tr!("Repeat"), Icon::Repeat);
        let position = bar::position_slider(&panel);
        let volume = bar::volume_slider(&panel);
        let player = button(tr!("Players"), Icon::Players);

        let first = BoxSizer::builder(Orientation::Horizontal).build();
        let beside = SizerFlag::Expand | SizerFlag::Right;
        first.add(&now.button, 1, beside, gap);
        first.add(&previous, 0, beside, gap);
        first.add(&play, 0, beside, gap);
        first.add(&next, 0, beside, gap);
        first.add(&shuffle, 0, beside, gap);
        first.add(&repeat, 0, SizerFlag::Expand, 0);
        let second = BoxSizer::builder(Orientation::Horizontal).build();
        second.add(&position, 3, beside, gap);
        second.add(&volume, 2, beside, gap);
        second.add(&player, 0, SizerFlag::AlignCenterVertical, 0);
        let rows = BoxSizer::builder(Orientation::Vertical).build();
        rows.add_sizer(&first, 0, SizerFlag::Expand | SizerFlag::Bottom, gap);
        rows.add_sizer(&second, 0, SizerFlag::Expand, 0);
        let sizer = BoxSizer::builder(Orientation::Horizontal).build();
        let around = SizerFlag::AlignCenterVertical | SizerFlag::All;
        sizer.add(&cover, 0, around, gap);
        sizer.add_sizer(&rows, 1, SizerFlag::Expand | SizerFlag::All, gap);
        panel.set_sizer(sizer, true);
        Self {
            panel,
            cover,
            image: RefCell::default(),
            cover_name: RefCell::default(),
            covered: Cell::new(false),
            now,
            previous,
            play,
            next,
            shuffle,
            repeat,
            position,
            volume,
            player,
            at: Cell::new(0),
            playing: Cell::new(None),
            length: Cell::new(1.0),
            volume_moved: Rc::default(),
            players: RefCell::default(),
        }
    }

    pub fn bind(app: &Rc<App>) {
        let bar = &app.player_bar;
        for (button, command) in [
            (&bar.now.button, id::PLAYER_WINDOW),
            (&bar.previous, id::PREVIOUS),
            (&bar.play, id::PLAY_PAUSE),
            (&bar.next, id::NEXT),
        ] {
            let weak = Rc::downgrade(app);
            button.on_click(move |_| {
                if let Some(app) = weak.upgrade() {
                    app.command(command);
                }
            });
        }
        let weak = Rc::downgrade(app);
        bar.shuffle.on_toggle(move |_| {
            if let Some(app) = weak.upgrade() {
                app.command(id::SHUFFLE);
            }
        });
        let weak = Rc::downgrade(app);
        bar.repeat.on_click(move |_| {
            if let Some(app) = weak.upgrade() {
                app.repeat_menu();
            }
        });
        let weak = Rc::downgrade(app);
        bar.player.on_click(move |_| {
            if let Some(app) = weak.upgrade() {
                app.players_menu();
            }
        });
        bar::bind_sliders(app, &bar.position, &bar.volume, &bar.volume_moved);
        let weak = Rc::downgrade(app);
        bar.panel.on_char_hook(move |event| {
            let (Some(app), WindowEventData::Keyboard(key)) = (weak.upgrade(), &event) else {
                return;
            };
            event.skip(!app.player_bar_key(key));
        });
    }

    fn buttons(&self) -> [&dyn WxWidget; 6] {
        [
            &self.now.button,
            &self.previous,
            &self.play,
            &self.next,
            &self.shuffle,
            &self.repeat,
        ]
    }

    pub fn has_focus(&self) -> bool {
        crate::platform::has_focus_within(self.panel.get_handle())
    }

    pub fn set_focus(&self) {
        self.buttons()[self.at.get()].set_focus();
    }

    /// The last thing in the window.
    pub fn focus_end(&self) {
        self.player.set_focus();
    }
}

impl App {
    /// The buttons are one stop, the sliders and the player one each. Gives whether the key
    /// did something.
    fn player_bar_key(self: &Rc<Self>, key: &wxdragon::event::KeyboardEvent) -> bool {
        let bar = &self.player_bar;
        let buttons = bar.buttons();
        let Some(at) = buttons.iter().position(|b| b.has_focus()) else {
            if tab(key) == Some(false)
                && crate::platform::has_focus_within(bar.position.get_handle())
            {
                bar.set_focus();
                return true;
            }
            if tab(key) == Some(true) && bar.player.has_focus() {
                self.sidebar.search.set_focus();
                return true;
            }
            return false;
        };
        match (tab(key), Move::of(key)) {
            (Some(true), _) => bar.position.set_focus(),
            (Some(false), _) => self.focus_list(),
            (None, Some(to)) => bar.at.set(to.go(at, &buttons)),
            _ => return false,
        }
        true
    }

    fn repeat_menu(self: &Rc<Self>) {
        let now = self.with_queue(|q| q.repeat).unwrap_or_default();
        let mut menu = Menu::builder().build();
        for (command, repeat) in [
            (id::REPEAT_OFF, Repeat::Off),
            (id::REPEAT_ONE, Repeat::One),
            (id::REPEAT_ALL, Repeat::All),
        ] {
            menu.append(command, repeat.label(), "", ItemKind::Radio);
            menu.check_item(command, repeat == now);
        }
        self.player_bar.repeat.popup_menu(&mut menu, None);
    }

    fn players_menu(self: &Rc<Self>) {
        let here = self.here_id();
        let selected = self.selected().map(|p| p.id);
        let players: Vec<_> = self
            .live
            .borrow()
            .shown(here.as_deref())
            .into_iter()
            .map(|p| (p.id.clone(), p.name.clone()))
            .take(id::PLAYERS_LISTED)
            .collect();
        let mut menu = Menu::builder().build();
        for (i, (player, name)) in players.iter().enumerate() {
            let command = id::PLAYER_FIRST + i as Id;
            menu.append(command, &name.replace('&', "&&"), "", ItemKind::Radio);
            menu.check_item(command, Some(player) == selected.as_ref());
        }
        if !players.is_empty() {
            menu.append_separator();
        }
        menu.append(id::PAGE_PLAYERS, tr!("&All players"), "", ItemKind::Normal);
        let players = players.into_iter().map(|(player, _)| player).collect();
        self.player_bar.players.replace(players);
        self.player_bar.player.popup_menu(&mut menu, None);
    }

    /// The player at `row` of the menu.
    pub fn choose_listed_player(self: &Rc<Self>, row: usize) {
        let player = self.player_bar.players.borrow().get(row).cloned();
        if let Some(player) = player {
            self.select_player(&player, true);
        }
    }

    /// Brings the bar up to date. Only what changed is touched, since screen readers speak up
    /// when the control they're on changes.
    pub fn refresh_player_bar(self: &Rc<Self>) {
        let bar = &self.player_bar;
        let selected = self.selected();
        let live = self.live.borrow();
        let queue = selected.as_ref().and_then(|p| live.queue_of(p));
        let playing = selected
            .as_ref()
            .is_some_and(|p| live.leader(p).state == PlayState::Playing);
        if bar.playing.replace(Some(playing)) != Some(playing) {
            let (text, glyph) = if playing {
                (tr!("Pause"), Icon::Pause)
            } else {
                (tr!("Play"), Icon::Play)
            };
            bar.play.set_label(text);
            if let Some(icon) = icon(&bar.panel, glyph) {
                bar.play.set_bitmap(&icon, ButtonBitmapPosition::Left);
            }
        }
        let shuffle = queue.is_some_and(|q| q.shuffle);
        if bar.shuffle.get_value() != shuffle {
            bar.shuffle.set_value(shuffle);
        }
        let set = |button: &Button, text: &str| {
            if button.get_label() != text {
                button.set_label(text);
                bar.panel.layout();
            }
        };
        let repeat = queue.map(|q| q.repeat).unwrap_or_default();
        set(&bar.repeat, &tr!("Repeat: {what}", what = repeat.label()));
        let player = match &selected {
            Some(player) => tr!("Player: {name}", name = player.name).replace('&', "&&"),
            None => tr!("No players").to_owned(),
        };
        set(&bar.player, &player);
        let volume = selected
            .as_ref()
            .and_then(crate::model::Player::shown_volume);
        bar::show_volume(&bar.volume, &bar.volume_moved, volume);
        let image = queue.and_then(|q| q.image.clone());
        // The cover is the album's, when there is one.
        let cover_name = selected
            .as_ref()
            .and_then(|p| p.album.clone().or_else(|| p.title.clone()))
            .map(|name| tr!("Cover, {name}", name = name));
        drop(live);
        self.show_position(&bar.position, &bar.length);
        // A station can keep its picture while the title changes.
        if *bar.cover_name.borrow() != cover_name {
            if bar.covered.get() {
                platform::name_picture(&bar.cover, cover_name.as_deref());
            }
            bar.cover_name.replace(cover_name);
        }
        if *bar.image.borrow() != image {
            let side = bar.panel.from_dip_int(COVER) as u32;
            bar.cover.set_bitmap(&blank(side));
            platform::name_picture(&bar.cover, None);
            bar.covered.set(false);
            bar.image.replace(image.clone());
            let weak = Rc::downgrade(self);
            self.cover(image.clone().as_deref(), side, move |cover| {
                let Some(app) = weak.upgrade() else { return };
                let bar = &app.player_bar;
                if *bar.image.borrow() == image {
                    bar.cover.set_bitmap(cover);
                    platform::name_picture(&bar.cover, bar.cover_name.borrow().as_deref());
                    bar.covered.set(true);
                }
            });
        }
    }

    pub fn refresh_player_bar_position(&self) {
        self.show_position(&self.player_bar.position, &self.player_bar.length);
    }
}
