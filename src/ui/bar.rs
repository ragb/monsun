//! The controls of the selected player, under the pages.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use exact_slider::ExactSlider;
use serde_json::json;
use wx_utils::tasks::{sleep, spawn_for};
use wxdragon::prelude::*;

use super::App;
use super::commands as id;
use crate::model::{PlayState, Repeat};

/// How long a slider rests before its value is sent, so holding an arrow key sends one.
const SETTLE: Duration = Duration::from_millis(250);
/// How long the server's volume is ignored after the user moved the slider, so that it
/// doesn't jump back while they're moving it.
const HOLD: Duration = Duration::from_secs(2);

pub struct Bar {
    pub player: Choice,
    pub now_playing: TextCtrl,
    previous: Button,
    play: Button,
    next: Button,
    stop: Button,
    position: ExactSlider,
    volume: ExactSlider,
    mute: CheckBox,
    shuffle: CheckBox,
    repeat: Choice,
    /// The players in the choice: IDs and names.
    rows: RefCell<Vec<(String, String)>>,
    length: Cell<f64>,
    volume_moved: Cell<Option<Instant>>,
    /// Counts slider moves, so only the last one is sent.
    moves: Cell<u64>,
}

fn has_focus(widget: &impl WxWidget) -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus;
    use windows_sys::Win32::UI::WindowsAndMessaging::IsChild;
    let window = widget.get_handle();
    // SAFETY: queries about windows of this thread.
    unsafe {
        let focus = GetFocus();
        !focus.is_null() && (focus == window || IsChild(window, focus) != 0)
    }
}

impl Bar {
    pub fn new(panel: &Panel) -> (Self, BoxSizer) {
        let gap = panel.from_dip_int(6);
        let row = || BoxSizer::builder(Orientation::Horizontal).build();
        let label = |row: &BoxSizer, text: &str| {
            let label = StaticText::builder(panel).with_label(text).build();
            row.add(&label, 0, SizerFlag::AlignCenterVertical | SizerFlag::Right, gap);
        };

        let first = row();
        label(&first, "Pla&yer:");
        let player = Choice::builder(panel).with_size(Size::new(panel.from_dip_int(200), -1)).build();
        first.add(&player, 0, SizerFlag::AlignCenterVertical | SizerFlag::Right, gap * 2);
        label(&first, "&Now playing:");
        let now_playing = TextCtrl::builder(panel).with_style(TextCtrlStyle::ReadOnly).build();
        first.add(&now_playing, 1, SizerFlag::AlignCenterVertical, 0);

        let second = row();
        let button = |text: &str| {
            let button = Button::builder(panel).with_label(text).build();
            second.add(&button, 0, SizerFlag::AlignCenterVertical | SizerFlag::Right, gap);
            button
        };
        let previous = button("Previous");
        let play = button("Play");
        let next = button("Next");
        let stop = button("Stop");
        let slider = |name: &str, max: f64, step: f64, page: f64, unit: &str| {
            ExactSlider::builder(panel)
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
        };
        let position = slider("Position", 1.0, 5.0, 30.0, "sec");
        second.add(&position, 2, SizerFlag::AlignCenterVertical | SizerFlag::Right, gap);
        let volume = slider("Volume", 100.0, 2.0, 10.0, "%");
        second.add(&volume, 1, SizerFlag::AlignCenterVertical | SizerFlag::Right, gap);
        let check = |text: &str| {
            let check = CheckBox::builder(panel).with_label(text).build();
            second.add(&check, 0, SizerFlag::AlignCenterVertical | SizerFlag::Right, gap);
            check
        };
        let mute = check("Mute");
        let shuffle = check("Shuffle");
        label(&second, "Repeat:");
        let repeat = Choice::builder(panel)
            .with_choices(Repeat::ALL.iter().map(|r| r.label().to_owned()).collect())
            .with_selection(Some(0))
            .build();
        second.add(&repeat, 0, SizerFlag::AlignCenterVertical, 0);

        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        sizer.add_sizer(&first, 0, SizerFlag::Expand | SizerFlag::Bottom, gap);
        sizer.add_sizer(&second, 0, SizerFlag::Expand, 0);
        let bar = Self {
            player,
            now_playing,
            previous,
            play,
            next,
            stop,
            position,
            volume,
            mute,
            shuffle,
            repeat,
            rows: RefCell::default(),
            length: Cell::new(1.0),
            volume_moved: Cell::new(None),
            moves: Cell::new(0),
        };
        (bar, sizer)
    }

    pub fn has_focus(&self) -> bool {
        let controls: [&dyn WxWidget; 9] = [
            &self.player,
            &self.now_playing,
            &self.previous,
            &self.play,
            &self.next,
            &self.stop,
            &self.mute,
            &self.shuffle,
            &self.repeat,
        ];
        controls.iter().any(|c| c.has_focus()) || has_focus(&self.position) || has_focus(&self.volume)
    }

    pub fn bind(app: &Rc<App>) {
        let bar = &app.bar;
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

        let weak = Rc::downgrade(app);
        bar.player.on_selection_changed(move |_| {
            let Some(app) = weak.upgrade() else { return };
            let chosen = app.bar.player.get_selection().map(|i| i as usize);
            let chosen = chosen.and_then(|i| app.bar.rows.borrow().get(i).map(|(id, _)| id.clone()));
            if let Some(chosen) = chosen {
                app.select_player(&chosen, false);
            }
        });
        let weak = Rc::downgrade(app);
        bar.mute.on_toggled(move |_| with(&weak, |app| app.command(id::MUTE)));
        let weak = Rc::downgrade(app);
        bar.shuffle.on_toggled(move |_| with(&weak, |app| app.command(id::SHUFFLE)));
        let weak = Rc::downgrade(app);
        bar.repeat.on_selection_changed(move |_| {
            with(&weak, |app| {
                let i = app.bar.repeat.get_selection().unwrap_or(0) as usize;
                app.set_repeat(Repeat::ALL.get(i).copied().unwrap_or_default());
            });
        });
        let weak = Rc::downgrade(app);
        bar.volume.on_value_changed(move |value| {
            with(&weak, |app| {
                app.bar.volume_moved.set(Some(Instant::now()));
                app.once_settled(move |app| {
                    if let Some(player) = app.selected() {
                        app.set_volume(&player, value as u8);
                    }
                });
            });
        });
        let weak = Rc::downgrade(app);
        bar.position.on_value_changed(move |value| {
            with(&weak, |app| {
                app.once_settled(move |app| {
                    if let Some(player) = app.selected() {
                        let args = json!({ "player_id": player.id, "position": value as i64 });
                        app.send("players/cmd/seek", args, "Cannot move in the track");
                    }
                });
            });
        });
    }
}

fn with(app: &Weak<App>, act: impl FnOnce(&Rc<App>)) {
    if let Some(app) = app.upgrade() {
        act(&app);
    }
}

impl App {
    fn once_settled(self: &Rc<Self>, act: impl FnOnce(&Rc<Self>) + 'static) {
        let this = self.bar.moves.get() + 1;
        self.bar.moves.set(this);
        let weak = Rc::downgrade(self);
        spawn_for(&self.frame, async move {
            sleep(SETTLE).await;
            with(&weak, |app| {
                if app.bar.moves.get() == this {
                    act(app);
                }
            });
        });
    }

    /// Brings the controls up to date. Only what changed is touched, since screen readers
    /// speak up when the control they're on changes.
    pub fn refresh_bar(self: &Rc<Self>) {
        let bar = &self.bar;
        let live = self.live.borrow();
        let selected = self.selected();
        let here = self.here_id();

        let rows: Vec<(String, String)> =
            live.shown(here.as_deref()).into_iter().map(|p| (p.id.clone(), p.name.clone())).collect();
        if *bar.rows.borrow() != rows {
            bar.player.clear();
            for (_, name) in &rows {
                bar.player.append(name);
            }
            *bar.rows.borrow_mut() = rows;
        }
        let row = selected.as_ref().and_then(|s| bar.rows.borrow().iter().position(|(id, _)| *id == s.id));
        if let Some(row) = row
            && bar.player.get_selection() != Some(row as u32)
        {
            bar.player.set_selection(row as u32);
        }

        let text = self.now_playing_text();
        if bar.now_playing.get_value() != text {
            bar.now_playing.change_value(&text);
        }
        let playing = selected.as_ref().is_some_and(|p| p.state == PlayState::Playing);
        let action = if playing { "Pause" } else { "Play" };
        if bar.play.get_label() != action {
            bar.play.set_label(action);
        }
        let muted = selected.as_ref().is_some_and(|p| p.muted);
        if bar.mute.get_value() != muted {
            bar.mute.set_value(muted);
        }
        let held = bar.volume_moved.get().is_some_and(|at| at.elapsed() < HOLD);
        let volume = selected.as_ref().and_then(crate::model::Player::shown_volume);
        if let Some(volume) = volume
            && !held
            && !bar.volume.is_editing()
            && bar.volume.value() != f64::from(volume)
        {
            let _ = bar.volume.set_value(f64::from(volume));
        }

        let queue = selected.as_ref().and_then(|p| live.queue_of(p));
        let (shuffle, repeat) = queue.map_or((false, Repeat::Off), |q| (q.shuffle, q.repeat));
        if bar.shuffle.get_value() != shuffle {
            bar.shuffle.set_value(shuffle);
        }
        let repeat_row = Repeat::ALL.iter().position(|r| *r == repeat).unwrap_or(0) as u32;
        if bar.repeat.get_selection() != Some(repeat_row) {
            bar.repeat.set_selection(repeat_row);
        }
        if let Some(menu) = self.frame.get_menu_bar() {
            menu.check_item(id::SHUFFLE, shuffle);
            menu.check_item(
                match repeat {
                    Repeat::Off => id::REPEAT_OFF,
                    Repeat::One => id::REPEAT_ONE,
                    Repeat::All => id::REPEAT_ALL,
                },
                true,
            );
            menu.check_item(id::AUTOPLAY, queue.is_some_and(|q| q.autoplay));
            menu.check_item(id::PLAY_HERE, self.config.borrow().player_enabled);
        }
        drop(live);
        self.refresh_position();
    }

    /// Moves the position slider along. Left alone while the user is on it, or a screen
    /// reader would read every second out.
    pub fn refresh_position(self: &Rc<Self>) {
        let bar = &self.bar;
        if has_focus(&bar.position) || bar.position.is_editing() {
            return;
        }
        let (position, length) = self.position().unwrap_or((0.0, None));
        let length = length.unwrap_or(1.0).max(1.0).round();
        if bar.length.get() != length {
            // Down first, so the value always fits.
            let _ = bar.position.set_value(0.0);
            let _ = bar.position.set_range(0.0, length);
            bar.length.set(length);
        }
        let position = position.min(length).round();
        if bar.position.value() != position {
            let _ = bar.position.set_value(position);
        }
    }

    /// How far the selected player is, and how long the track is if it's known.
    pub fn position(&self) -> Option<(f64, Option<f64>)> {
        let player = self.selected()?;
        let live = self.live.borrow();
        let leader = live.leader(&player);
        Some(match live.queue_of(&player) {
            Some(queue) if queue.current_item_id.is_some() => {
                (queue.position.seconds(queue.state), queue.seconds.or(leader.seconds))
            }
            _ => (leader.position.seconds(leader.state), leader.seconds),
        })
    }

    /// "Song by Artist, from Album", for the selected player.
    pub fn now_playing_text(&self) -> String {
        let Some(player) = self.selected() else {
            return if self.is_connected() { "No players" } else { "Not connected" }.into();
        };
        describe_playing(&self.live.borrow(), &player)
    }
}

/// What `player` plays, in full.
pub fn describe_playing(live: &super::live::Live, player: &crate::model::Player) -> String {
    let leader = live.leader(player);
    let Some(mut text) = leader.now_playing() else { return "Nothing".into() };
    if let Some(album) = leader.album.as_ref().filter(|a| !a.is_empty()) {
        text = format!("{text}, from {album}");
    }
    if leader.state == PlayState::Paused {
        text.push_str(", paused");
    }
    text
}
