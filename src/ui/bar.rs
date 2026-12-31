//! What the selected player plays: a button in the window, and the window of controls it opens.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use exact_slider::ExactSlider;
use serde_json::json;
use wx_utils::tasks::{sleep, spawn_for};
use wxdragon::prelude::*;

use super::App;
use super::commands::{self, self as id};
use crate::model::{PlayState, Repeat};
use crate::platform;

/// How long a slider rests before its value is sent, so holding an arrow key sends one.
const SETTLE: Duration = Duration::from_millis(250);
/// How long the server's volume is ignored after the user moved the slider, so that it
/// doesn't jump back while they're moving it.
const HOLD: Duration = Duration::from_secs(2);

/// The button that says what's playing.
pub struct NowPlaying {
    pub button: Button,
    /// What it says, without and with the volume.
    text: RefCell<(String, String)>,
}

impl NowPlaying {
    pub fn new(panel: &Panel) -> Self {
        // A size of its own, or a long title would widen the window.
        let button = Button::builder(panel)
            .with_label(tr!("Not connected"))
            .with_size(Size::new(panel.from_dip_int(200), -1))
            .with_style(ButtonStyle::Left)
            .build();
        button.set_tooltip(tr!("Opens the player's controls"));
        Self {
            button,
            text: RefCell::default(),
        }
    }

    fn show(&self, text: String, volume: &str) {
        let full = format!("{text}{volume}");
        let shown = self.text.borrow().clone();
        // Screen readers read the whole button when it changes under them. The volume is said
        // by itself as it changes, and goes in here once they've moved on.
        if shown.1 == full || (shown.0 == text && self.button.has_focus()) {
            return;
        }
        self.button.set_label(&full.replace('&', "&&"));
        self.text.replace((text, full));
    }
}

fn slider(
    parent: &impl WxWidget,
    name: &str,
    max: f64,
    step: f64,
    page: f64,
    unit: &str,
) -> ExactSlider {
    ExactSlider::builder(parent)
        .with_name(name)
        .with_range(0.0, max)
        .with_resolution(1.0)
        .with_step(step)
        .with_page_step(page)
        .with_precision(0)
        .with_unit(unit)
        .with_value_label(true)
        .build()
        .expect("the ranges are valid")
}

pub fn position_slider(parent: &impl WxWidget) -> ExactSlider {
    slider(parent, tr!("Position"), 1.0, 5.0, 30.0, tr!("sec"))
}

pub fn volume_slider(parent: &impl WxWidget) -> ExactSlider {
    slider(parent, tr!("Volume"), 100.0, 2.0, 10.0, "%")
}

/// Moves the volume slider to what the server says, unless the user is moving it.
pub fn show_volume(slider: &ExactSlider, moved: &Cell<Option<Instant>>, volume: Option<u8>) {
    let held = moved.get().is_some_and(|at| at.elapsed() < HOLD);
    if let Some(volume) = volume
        && !held
        && !slider.is_editing()
        && slider.value() != f64::from(volume)
    {
        let _ = slider.set_value(f64::from(volume));
    }
}

/// Makes the sliders move the selected player.
pub fn bind_sliders(
    app: &Rc<App>,
    position: &ExactSlider,
    volume: &ExactSlider,
    moved: &Rc<Cell<Option<Instant>>>,
) {
    let weak = Rc::downgrade(app);
    let moved = Rc::clone(moved);
    volume.on_value_changed(move |value| {
        moved.set(Some(Instant::now()));
        with(&weak, |app| {
            app.once_settled(move |app| {
                if let Some(player) = app.selected() {
                    app.set_volume(&player, value as u8);
                }
            });
        });
    });
    let weak = Rc::downgrade(app);
    position.on_value_changed(move |value| {
        with(&weak, |app| {
            app.once_settled(move |app| {
                if let Some(player) = app.selected() {
                    let args = json!({ "player_id": player.id, "position": value as i64 });
                    app.send("players/cmd/seek", args, tr!("Cannot move in the track"));
                }
            });
        });
    });
}

/// The controls in the player window, while it's open.
pub struct Bar {
    player: Choice,
    now_playing: TextCtrl,
    previous: Button,
    play: Button,
    next: Button,
    stop: Button,
    favorite: Button,
    position: ExactSlider,
    volume: ExactSlider,
    mute: CheckBox,
    shuffle: CheckBox,
    repeat: Choice,
    crossfade: CheckBox,
    /// The players in the choice: IDs and names.
    rows: RefCell<Vec<(String, String)>>,
    length: Cell<f64>,
    volume_moved: Rc<Cell<Option<Instant>>>,
}

impl Bar {
    fn new(dialog: &Dialog) -> (Self, BoxSizer) {
        let gap = dialog.from_dip_int(8);
        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        let row = || BoxSizer::builder(Orientation::Horizontal).build();
        let label = |row: &BoxSizer, text: &str| {
            let label = StaticText::builder(dialog).with_label(text).build();
            row.add(
                &label,
                0,
                SizerFlag::AlignCenterVertical | SizerFlag::Right,
                gap,
            );
        };

        let first = row();
        label(&first, tr!("Pla&yer:"));
        let player = Choice::builder(dialog).build();
        first.add(&player, 1, SizerFlag::AlignCenterVertical, 0);
        let second = row();
        label(&second, tr!("&Now playing:"));
        let now_playing = TextCtrl::builder(dialog)
            .with_size(Size::new(dialog.from_dip_int(360), -1))
            .with_style(TextCtrlStyle::ReadOnly)
            .build();
        second.add(&now_playing, 1, SizerFlag::AlignCenterVertical, 0);

        let buttons = row();
        let button = |text: &str| {
            let button = Button::builder(dialog).with_label(text).build();
            buttons.add(
                &button,
                0,
                SizerFlag::AlignCenterVertical | SizerFlag::Right,
                gap,
            );
            button
        };
        let previous = button(tr!("Pre&vious"));
        let play = button(tr!("&Play"));
        let next = button(tr!("Ne&xt"));
        let stop = button(tr!("&Stop"));
        let favorite = button(tr!("Add to &favorites"));
        let position = position_slider(dialog);
        let volume = volume_slider(dialog);
        let options = row();
        let check = |text: &str| {
            let check = CheckBox::builder(dialog).with_label(text).build();
            options.add(
                &check,
                0,
                SizerFlag::AlignCenterVertical | SizerFlag::Right,
                gap * 2,
            );
            check
        };
        let mute = check(tr!("&Mute"));
        let shuffle = check(tr!("S&huffle"));
        label(&options, tr!("&Repeat:"));
        let repeat = Choice::builder(dialog)
            .with_choices(Repeat::ALL.iter().map(|r| r.label().to_owned()).collect())
            .with_selection(Some(0))
            .build();
        options.add(
            &repeat,
            0,
            SizerFlag::AlignCenterVertical | SizerFlag::Right,
            gap * 2,
        );
        let crossfade = check(tr!("Crossf&ade"));

        for row in [&first, &second, &buttons] {
            sizer.add_sizer(row, 0, SizerFlag::Expand | SizerFlag::All, gap);
        }
        for slider in [&position, &volume] {
            sizer.add(slider, 0, SizerFlag::Expand | SizerFlag::All, gap);
        }
        sizer.add_sizer(&options, 0, SizerFlag::Expand | SizerFlag::All, gap);
        let bar = Self {
            player,
            now_playing,
            previous,
            play,
            next,
            stop,
            favorite,
            position,
            volume,
            mute,
            shuffle,
            repeat,
            crossfade,
            rows: RefCell::default(),
            length: Cell::new(1.0),
            volume_moved: Rc::default(),
        };
        (bar, sizer)
    }

    fn bind(self: &Rc<Self>, app: &Rc<App>) {
        let bar = self;
        let run = |command: Id| {
            let weak = Rc::downgrade(app);
            move |_: wxdragon::event::button_events::ButtonEventData| {
                if let Some(app) = weak.upgrade() {
                    app.command(command);
                }
            }
        };
        bar.previous.on_click(run(id::PREVIOUS));
        bar.play.on_click(run(id::PLAY_PAUSE));
        bar.next.on_click(run(id::NEXT));
        bar.stop.on_click(run(id::STOP));
        bar.favorite.on_click(run(id::FAVORITE_PLAYING));

        let weak = Rc::downgrade(app);
        let this = Rc::downgrade(bar);
        bar.player.on_selection_changed(move |_| {
            let (Some(app), Some(bar)) = (weak.upgrade(), this.upgrade()) else {
                return;
            };
            let chosen = bar.player.get_selection().map(|i| i as usize);
            let chosen = chosen.and_then(|i| bar.rows.borrow().get(i).map(|(id, _)| id.clone()));
            if let Some(chosen) = chosen {
                app.select_player(&chosen, false);
            }
        });
        let weak = Rc::downgrade(app);
        bar.mute
            .on_toggled(move |_| with(&weak, |app| app.command(id::MUTE)));
        let weak = Rc::downgrade(app);
        bar.shuffle
            .on_toggled(move |_| with(&weak, |app| app.command(id::SHUFFLE)));
        let weak = Rc::downgrade(app);
        bar.crossfade
            .on_toggled(move |_| with(&weak, |app| app.command(id::CROSSFADE)));
        let weak = Rc::downgrade(app);
        let repeat = bar.repeat;
        bar.repeat.on_selection_changed(move |_| {
            with(&weak, |app| {
                let i = repeat.get_selection().unwrap_or(0) as usize;
                app.set_repeat(Repeat::ALL.get(i).copied().unwrap_or_default());
            });
        });
        bind_sliders(app, &bar.position, &bar.volume, &bar.volume_moved);
    }
}

fn with(app: &Weak<App>, act: impl FnOnce(&Rc<App>)) {
    if let Some(app) = app.upgrade() {
        act(&app);
    }
}

/// The command a key stands for in the player window. The keys are the menus' own, which only
/// work in the main window.
fn command_of(key: &wxdragon::event::KeyboardEvent) -> Option<Id> {
    let code = key.get_key_code()?;
    let letter = u32::try_from(code).ok().and_then(char::from_u32);
    Some(
        match (code, key.control_down(), key.shift_down(), key.alt_down()) {
            (WXK_F8, false, false, false) => id::PLAY_PAUSE,
            (WXK_F8, false, true, false) => id::STOP,
            (WXK_F7, false, false, false) => id::PREVIOUS,
            (WXK_F9, false, false, false) => id::NEXT,
            (WXK_F7, false, true, false) => id::REWIND,
            (WXK_F9, false, true, false) => id::FORWARD,
            (WXK_UP, true, false, false) => id::VOLUME_UP,
            (WXK_DOWN, true, false, false) => id::VOLUME_DOWN,
            (_, true, false, false) => match letter? {
                'M' => id::MUTE,
                'T' => id::WHATS_PLAYING,
                'P' => id::NEXT_PLAYER,
                'H' => id::SHUFFLE,
                _ => return None,
            },
            (_, true, true, false) if letter? == 'D' => id::FAVORITE_PLAYING,
            _ => return None,
        },
    )
}

impl App {
    /// Shows the player's controls until the user closes them, and goes back to the list.
    pub fn player_window(self: &Rc<Self>) {
        if self.bar.borrow().is_some() {
            return;
        }
        let dialog = Dialog::builder(&self.frame, tr!("Player controls")).build();
        let (bar, sizer) = Bar::new(&dialog);
        let bar = Rc::new(bar);
        let close = Button::builder(&dialog)
            .with_id(ID_CANCEL)
            .with_label(tr!("&Close"))
            .build();
        wx_utils::add_single_button_footer(sizer, close);
        dialog.set_escape_id(ID_CANCEL);
        bar.bind(self);
        self.bar.replace(Some(Rc::clone(&bar)));
        self.refresh_bar();
        dialog.set_sizer_and_fit(sizer, true);
        dialog.centre();
        let weak = Rc::downgrade(self);
        dialog.on_char_hook(move |event| {
            let WindowEventData::Keyboard(key) = &event else {
                return;
            };
            let command = command_of(key);
            event.skip(command.is_none());
            if let Some(command) = command {
                with(&weak, |app| app.command(command));
            }
        });
        bar.play.set_focus();
        dialog.show_modal();
        self.bar.take();
        dialog.destroy();
        self.focus_list();
    }

    fn once_settled(self: &Rc<Self>, act: impl FnOnce(&Rc<Self>) + 'static) {
        let this = self.slider_moves.get() + 1;
        self.slider_moves.set(this);
        let weak = Rc::downgrade(self);
        spawn_for(&self.frame, async move {
            sleep(SETTLE).await;
            with(&weak, |app| {
                if app.slider_moves.get() == this {
                    act(app);
                }
            });
        });
    }

    /// Brings the button up to date with what's playing.
    pub fn refresh_now(&self) {
        let Some(player) = self.selected() else {
            return self.player_bar.now.show(self.now_playing_text(), "");
        };
        let live = self.live.borrow();
        let leader = live.leader(&player);
        let text = match leader.now_playing() {
            Some(what) => {
                let player = &player.name;
                match leader.state {
                    PlayState::Playing => tr!("{what}, playing on {player}", what, player),
                    PlayState::Paused => tr!("{what}, paused on {player}", what, player),
                    PlayState::Idle => tr!("{what}, stopped on {player}", what, player),
                }
            }
            None => tr!("Nothing playing on {player}", player = player.name),
        };
        let volume = match player.shown_volume() {
            _ if player.muted => format!(", {}", tr!("muted")),
            Some(volume) => format!(", {}", tr!("volume {volume}%", volume)),
            None => String::new(),
        };
        drop(live);
        self.player_bar.now.show(text, &volume);
    }

    /// Brings the controls up to date. Only what changed is touched, since screen readers
    /// speak up when the control they're on changes.
    pub fn refresh_bar(&self) {
        let Some(bar) = self.bar.borrow().clone() else {
            return;
        };
        let live = self.live.borrow();
        let selected = self.selected();
        let here = self.here_id();

        let rows: Vec<(String, String)> = live
            .shown(here.as_deref())
            .into_iter()
            .map(|p| (p.id.clone(), p.name.clone()))
            .collect();
        if *bar.rows.borrow() != rows {
            bar.player.clear();
            for (_, name) in &rows {
                bar.player.append(name);
            }
            *bar.rows.borrow_mut() = rows;
        }
        let row = selected
            .as_ref()
            .and_then(|s| bar.rows.borrow().iter().position(|(id, _)| *id == s.id));
        if let Some(row) = row
            && bar.player.get_selection() != Some(row as u32)
        {
            bar.player.set_selection(row as u32);
        }

        let text = self.now_playing_text();
        if bar.now_playing.get_value() != text {
            bar.now_playing.change_value(&text);
        }
        let playing = selected
            .as_ref()
            .is_some_and(|p| p.state == PlayState::Playing);
        let action = if playing { tr!("&Pause") } else { tr!("&Play") };
        if bar.play.get_label() != action {
            bar.play.set_label(action);
        }
        let muted = selected.as_ref().is_some_and(|p| p.muted);
        if bar.mute.get_value() != muted {
            bar.mute.set_value(muted);
        }
        let volume = selected
            .as_ref()
            .and_then(crate::model::Player::shown_volume);
        show_volume(&bar.volume, &bar.volume_moved, volume);

        let queue = selected.as_ref().and_then(|p| live.queue_of(p));
        let (shuffle, repeat) = queue.map_or((false, Repeat::Off), |q| (q.shuffle, q.repeat));
        if bar.shuffle.get_value() != shuffle {
            bar.shuffle.set_value(shuffle);
        }
        let repeat_row = Repeat::ALL.iter().position(|r| *r == repeat).unwrap_or(0) as u32;
        if bar.repeat.get_selection() != Some(repeat_row) {
            bar.repeat.set_selection(repeat_row);
        }
        let (crossfade, can_change) = queue.map_or((false, false), |q| {
            (q.crossfade, q.crossfade || q.can_crossfade)
        });
        if bar.crossfade.get_value() != crossfade {
            bar.crossfade.set_value(crossfade);
        }
        if bar.crossfade.is_enabled() != can_change {
            bar.crossfade.enable(can_change);
        }
        drop(live);
        self.refresh_position();
    }

    /// Ticks the menu items that are on.
    pub fn refresh_menu(&self) {
        let Some(menu) = self.frame.get_menu_bar() else {
            return;
        };
        let queue = self
            .queue_id()
            .and_then(|q| self.live.borrow().queues.get(&q).cloned());
        menu.check_item(id::SHUFFLE, queue.as_ref().is_some_and(|q| q.shuffle));
        menu.check_item(
            match queue.as_ref().map(|q| q.repeat).unwrap_or_default() {
                Repeat::Off => id::REPEAT_OFF,
                Repeat::One => id::REPEAT_ONE,
                Repeat::All => id::REPEAT_ALL,
            },
            true,
        );
        menu.check_item(id::AUTOPLAY, queue.as_ref().is_some_and(|q| q.autoplay));
        menu.check_item(id::CROSSFADE, queue.as_ref().is_some_and(|q| q.crossfade));
        // Where the player can't, it can still be turned off.
        let can_change = queue.is_some_and(|q| q.crossfade || q.can_crossfade);
        if let Some(item) = menu.find_item(id::CROSSFADE)
            && item.is_enabled() != can_change
        {
            item.enable(can_change);
        }
        let config = self.config.borrow();
        menu.check_item(id::HIDE_PLAYED, config.hide_played);
        self.player_items(self.player_meant().as_ref()).show(&menu);
        commands::show_account(
            &menu,
            self.account
                .borrow()
                .as_ref()
                .map(|_| config.user_name.as_str()),
        );
    }

    /// Moves the position slider along. Left alone while the user is on it, or a screen
    /// reader would read every second out.
    pub fn refresh_position(&self) {
        let bar = self.bar.borrow().clone();
        if let Some(bar) = bar {
            self.show_position(&bar.position, &bar.length);
        }
    }

    pub fn show_position(&self, slider: &ExactSlider, shown_length: &Cell<f64>) {
        if platform::has_focus_within(slider.get_handle()) || slider.is_editing() {
            return;
        }
        let (position, length) = self.position().unwrap_or((0.0, None));
        let length = length.unwrap_or(1.0).max(1.0).round();
        if shown_length.get() != length {
            // Down first, so the value always fits.
            let _ = slider.set_value(0.0);
            let _ = slider.set_range(0.0, length);
            shown_length.set(length);
        }
        let position = position.min(length).round();
        if slider.value() != position {
            let _ = slider.set_value(position);
        }
    }

    /// How far the selected player is, and how long the track is if it's known.
    pub fn position(&self) -> Option<(f64, Option<f64>)> {
        let (position, seconds, _) = self.live.borrow().position(&self.selected()?);
        Some((position, seconds))
    }

    /// "Song by Artist, from Album", for the selected player.
    pub fn now_playing_text(&self) -> String {
        let Some(player) = self.selected() else {
            return if self.is_connected() {
                tr!("No players")
            } else {
                tr!("Not connected")
            }
            .into();
        };
        describe_playing(&self.live.borrow(), &player)
    }
}

/// What `player` plays, in full.
pub fn describe_playing(live: &crate::live::Live, player: &crate::model::Player) -> String {
    let leader = live.leader(player);
    let Some(mut text) = leader.now_playing() else {
        return tr!("Nothing").into();
    };
    if let Some(album) = leader.album.as_ref().filter(|a| !a.is_empty()) {
        text = tr!("{what}, from {album}", what = text, album);
    }
    if leader.state == PlayState::Paused {
        text.push_str(&format!(", {}", tr!("paused")));
    }
    text
}
