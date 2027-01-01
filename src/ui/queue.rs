//! The queue page: what plays next on the selected player.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use quiet_list::Select;
use serde_json::{Value, json};
use wxdragon::prelude::*;

use super::App;
use super::choosers::{crossfade, one_of};
use super::commands as id;
use super::list::{List, Look, Row};
use crate::model::{Fade, FadeLength, Item, QueueItem};
use crate::rows::Rows;

/// How fast podcasts and audiobooks can play. The server takes 0.5 to 3.
const SPEEDS: [f64; 11] = [0.5, 0.75, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0];

pub struct QueuePage {
    pub panel: Panel,
    save: Button,
    clear: Button,
    pub list: List,
    rows: Rc<RefCell<Rows>>,
    items: RefCell<Vec<QueueItem>>,
    /// The queue whose items are shown.
    shown: RefCell<Option<String>>,
    /// The playing item, as the rows show it.
    current: RefCell<Option<String>>,
    /// Counts requests, so an old answer doesn't replace a newer one.
    requests: Cell<u64>,
}

impl QueuePage {
    pub fn new(parent: &Panel, rows: Rc<RefCell<Rows>>) -> Self {
        let panel = Panel::builder(parent).build();
        let button = |text: &str| Button::builder(&panel).with_label(text).build();
        let save = button(tr!("Save the queue as a playlist"));
        let clear = button(tr!("Clear the queue"));
        let list = List::new(&panel, tr!("Queue"), true);
        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        let gap = panel.from_dip_int(6);
        let row = BoxSizer::builder(Orientation::Horizontal).build();
        row.add(&save, 0, SizerFlag::Right, gap);
        row.add(&clear, 0, SizerFlag::Right, gap);
        sizer.add_sizer(&row, 0, SizerFlag::All, gap);
        sizer.add(&list.panel, 1, SizerFlag::Expand, 0);
        panel.set_sizer(sizer, true);
        Self {
            panel,
            save,
            clear,
            list,
            rows,
            items: RefCell::default(),
            shown: RefCell::default(),
            current: RefCell::default(),
            requests: Cell::new(0),
        }
    }

    pub fn bind(app: &Rc<App>) {
        let page = &app.queue;
        for (button, command) in [(&page.save, id::QUEUE_SAVE), (&page.clear, id::QUEUE_CLEAR)] {
            let weak = Rc::downgrade(app);
            button.on_click(move |_| {
                if let Some(app) = weak.upgrade() {
                    app.command(command);
                }
            });
        }
        let list = &app.queue.list;
        list.show_pictures(app);
        let weak = Rc::downgrade(app);
        list.on_key_down(move |event| {
            let (Some(app), WindowEventData::Keyboard(key)) = (weak.upgrade(), event) else {
                return false;
            };
            let command = match (
                key.get_key_code().unwrap_or(0),
                key.control_down(),
                key.shift_down(),
                key.alt_down(),
            ) {
                (WXK_RETURN | WXK_NUMPAD_ENTER, false, false, false) => {
                    app.play_queue_item();
                    return true;
                }
                (WXK_BACK, false, false, false) => id::BACK,
                (WXK_DELETE | WXK_NUMPAD_DELETE, false, false, false) => id::QUEUE_REMOVE,
                (WXK_UP, false, false, true) => id::QUEUE_UP,
                (WXK_DOWN, false, false, true) => id::QUEUE_DOWN,
                _ => return false,
            };
            app.command(command);
            true
        });
        let weak = Rc::downgrade(app);
        list.on_activate(move || {
            if let Some(app) = weak.upgrade() {
                app.play_queue_item();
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
            let Some(item) = app.queue.selected() else {
                return;
            };
            let mut menu = Menu::builder()
                .append_item(id::OPEN, tr!("&Play from here"), "")
                .append_item(
                    id::QUEUE_REMOVE,
                    &menu!("&Remove from the queue\tDelete"),
                    "",
                )
                .append_item(id::QUEUE_UP, &menu!("Move &up\tAlt+Up"), "")
                .append_item(id::QUEUE_DOWN, &menu!("Move &down\tAlt+Down"), "")
                .build();
            if let Some(media) = &item.media {
                menu.append_separator();
                super::music::append_item_commands(&menu, media, super::music::Over::Queue);
            }
            app.queue.list.popup_menu(&mut menu);
        });
    }

    pub fn selected(&self) -> Option<QueueItem> {
        let id = self.list.selected()?;
        self.items.borrow().iter().find(|i| i.id == id).cloned()
    }

    /// Words the rows anew, after a change in what they say.
    pub fn reword(&self) {
        let current = self.current.borrow().clone();
        self.show_rows(current.as_deref(), Select::Keep);
    }

    fn show_rows(&self, current: Option<&str>, select: Select<String>) {
        let items = self.items.borrow();
        let wording = self.rows.borrow();
        let media = items.iter().filter_map(|i| i.media.as_ref());
        let columns = wording.columns(media, false);
        let rows = items.iter().map(|item| {
            let playing = |label| {
                if Some(item.id.as_str()) == current {
                    tr!("Now playing: {label}", label)
                } else {
                    label
                }
            };
            let mut cells = wording.queue_cells(item, &columns);
            cells[0] = playing(std::mem::take(&mut cells[0]));
            Row {
                key: item.id.clone(),
                label: playing(wording.queue_item(item)),
                cells,
                image: item.image.clone(),
            }
        });
        let rows = rows.collect();
        let headings = std::iter::once(tr!("Title")).chain(columns.iter().map(|c| c.heading()));
        let look = Look::Table(headings.map(str::to_owned).collect());
        drop((items, wording));
        self.list.update(look, rows, select);
        *self.current.borrow_mut() = current.map(str::to_owned);
    }
}

impl App {
    /// The ID of the queue the selected player plays from.
    pub fn queue_id(&self) -> Option<String> {
        let player = self.selected()?;
        let live = self.live.borrow();
        live.queue_of(&player).map(|q| q.id.clone())
    }

    /// Shows the selected player's queue, reading its items if it's another one than before.
    pub fn refresh_queue(self: &Rc<Self>) {
        let queue = self.queue_id();
        if *self.queue.shown.borrow() != queue {
            self.reload_queue();
            return;
        }
        let live = self.live.borrow();
        let current = queue
            .and_then(|q| live.queues.get(&q))
            .and_then(|q| q.current_item_id.clone());
        drop(live);
        if *self.queue.current.borrow() != current {
            self.queue.show_rows(current.as_deref(), Select::Keep);
        }
    }

    pub fn reload_queue(self: &Rc<Self>) {
        const PAGE: usize = 500;
        let page = &self.queue;
        let request = page.requests.get() + 1;
        page.requests.set(request);
        let queue = self.queue_id();
        let same = *page.shown.borrow() == queue;
        page.shown.replace(queue.clone());
        let (Some(queue), Some(client)) = (queue, self.client()) else {
            page.items.borrow_mut().clear();
            page.show_rows(None, Select::Start);
            return;
        };
        let work = async move {
            let mut items: Vec<QueueItem> = Vec::new();
            for offset in (0..).step_by(PAGE) {
                let args = json!({ "queue_id": queue, "limit": PAGE, "offset": offset });
                let answer = client.call("player_queues/items", args).await?;
                let rows = answer.as_array().map_or(0, Vec::len);
                items.extend(
                    answer
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(QueueItem::parse),
                );
                if rows < PAGE {
                    break;
                }
            }
            Ok::<_, crate::api::ApiError>(items)
        };
        self.work(work, move |app, items| {
            let page = &app.queue;
            if page.requests.get() != request {
                return;
            }
            let items = match items {
                Ok(items) => items,
                Err(e) => return tracing::warn!("cannot read the queue: {e}"),
            };
            page.items.replace(items);
            let live = app.live.borrow();
            let queue = page
                .shown
                .borrow()
                .clone()
                .and_then(|q| live.queues.get(&q).cloned());
            drop(live);
            let current = queue.and_then(|q| q.current_item_id);
            // Another queue starts at what's playing in it.
            let select = match &current {
                _ if same => Select::Keep,
                Some(current) => Select::Key(current.clone()),
                None => Select::Start,
            };
            page.show_rows(current.as_deref(), select);
        });
    }

    pub fn play_queue_item(self: &Rc<Self>) {
        if let (Some(item), Some(queue)) = (self.queue.selected(), self.queue_id()) {
            self.send(
                "player_queues/play_index",
                json!({ "queue_id": queue, "index": item.id }),
                tr!("Cannot play it"),
            );
        }
    }

    pub fn queue_command(
        self: &Rc<Self>,
        command: &'static str,
        more: Value,
        failed: &'static str,
    ) {
        let Some(queue) = self.queue_id() else {
            return self.fail(tr!("The selected player has no queue"));
        };
        let mut args = json!({ "queue_id": queue });
        if let (Some(args), Value::Object(more)) = (args.as_object_mut(), more) {
            args.extend(more);
        }
        self.send(command, args, failed);
    }

    pub fn move_queue_item(self: &Rc<Self>, by: i32) {
        let Some(item) = self.queue.selected() else {
            return;
        };
        let index = self.queue.list.selected_index().unwrap_or(0);
        let last = self.queue.list.len().saturating_sub(1);
        let place = index.saturating_add_signed(by as isize).min(last);
        if place == index {
            return self.cannot_move();
        }
        self.queue_command(
            "player_queues/move_item",
            json!({ "queue_item_id": item.id, "pos_shift": by }),
            tr!("Cannot move it"),
        );
        // The row keeps the focus as it moves, so nothing would be said.
        self.speech.say(&tr!("Moved to {place}", place = place + 1));
    }

    /// The row is at the end it was to be moved to.
    pub fn cannot_move(&self) {
        let text = tr!("Cannot move further");
        self.status(text);
        // At once, as the key may be held down.
        self.speech.say(text);
    }

    pub fn remove_queue_item(self: &Rc<Self>) {
        if let Some(item) = self.queue.selected() {
            self.queue_command(
                "player_queues/delete_item",
                json!({ "item_id_or_index": item.id }),
                tr!("Cannot remove it"),
            );
        }
    }

    pub fn clear_queue(self: &Rc<Self>) {
        if self.confirm(
            tr!("Take everything out of the queue and stop?"),
            tr!("Clear the queue"),
        ) {
            self.queue_command(
                "player_queues/clear",
                Value::Null,
                tr!("Cannot clear the queue"),
            );
        }
    }

    /// Asks how fast to play the podcast or audiobook that's on.
    pub fn choose_speed(self: &Rc<Self>) {
        let queue = self
            .queue_id()
            .and_then(|q| self.live.borrow().queues.get(&q).cloned());
        let Some(queue) = queue.filter(|q| q.current.as_ref().is_some_and(Item::is_spoken)) else {
            return self.fail(tr!(
                "Only podcasts and audiobooks can play faster or slower"
            ));
        };
        let now = queue.position.speed();
        let words = |speed: f64| {
            if speed == 1.0 {
                tr!("Normal").to_owned()
            } else {
                tr!("{speed} times", speed)
            }
        };
        let rows: Vec<String> = SPEEDS.iter().map(|s| words(*s)).collect();
        let start = SPEEDS
            .iter()
            .position(|s| *s >= now)
            .unwrap_or(SPEEDS.len() - 1);
        let Some(chosen) = one_of(
            &self.frame,
            tr!("Speed"),
            tr!("&Speed:"),
            tr!("&OK"),
            &rows,
            start,
        ) else {
            return;
        };
        let args = json!({ "queue_id": queue.id, "speed": SPEEDS[chosen] });
        self.send(
            "player_queues/set_playback_speed",
            args,
            tr!("Cannot change the speed"),
        );
        self.report(&tr!("Speed: {speed}", speed = rows[chosen]));
    }

    pub fn save_queue(self: &Rc<Self>) {
        if let Some(name) = wx_utils::prompt_text(
            &self.frame,
            tr!("Playlist name:"),
            tr!("Save the queue as a playlist"),
        ) {
            self.queue_command(
                "player_queues/save_as_playlist",
                json!({ "name": name }),
                tr!("Cannot save the playlist"),
            );
        }
    }

    pub fn toggle_shuffle(self: &Rc<Self>) {
        let on = !self.with_queue(|q| q.shuffle).unwrap_or(false);
        self.queue_command(
            "player_queues/shuffle",
            json!({ "shuffle_enabled": on }),
            tr!("Cannot shuffle"),
        );
        self.speech.say(if on {
            tr!("Shuffle on")
        } else {
            tr!("Shuffle off")
        });
    }

    pub fn toggle_autoplay(self: &Rc<Self>) {
        let on = !self.with_queue(|q| q.autoplay).unwrap_or(false);
        self.queue_command(
            "player_queues/autoplay",
            json!({ "autoplay_enabled": on }),
            tr!("Cannot change it"),
        );
    }

    pub fn toggle_crossfade(self: &Rc<Self>) {
        let Some((on, can)) = self.with_queue(|q| (!q.crossfade, q.can_crossfade)) else {
            return self.fail(tr!("The selected player has no queue"));
        };
        if on && !can {
            return self.fail(tr!("This player cannot crossfade the way it plays now"));
        }
        self.queue_command(
            "player_queues/crossfade",
            json!({ "crossfade_enabled": on }),
            tr!("Cannot change crossfade"),
        );
        self.speech.say(if on {
            tr!("Crossfade on")
        } else {
            tr!("Crossfade off")
        });
    }

    /// Asks how the selected player's queue fades, and for how long. The length is one for all
    /// players, and only for those who may change the server's settings: others aren't asked.
    pub fn crossfade_settings(self: &Rc<Self>) {
        let Some((queue, name)) = self.with_queue(|q| (q.id.clone(), q.name.clone())) else {
            return self.fail(tr!("The selected player has no queue"));
        };
        let args = json!({ "queue_id": queue });
        self.ask("config/player_queues/get", args, move |app, own| {
            let own = match own {
                Ok(own) => own,
                Err(e) => return app.fail(&tr!("Cannot read the crossfade settings: {e}", e)),
            };
            let args = json!({ "domain": "player_queues" });
            app.ask("config/core/get", args, move |app, all| {
                let all = all.unwrap_or_else(|e| {
                    tracing::debug!("config/core/get: {e}");
                    Value::Null
                });
                app.edit_crossfade(&queue, &name, &own, &all);
            });
        });
    }

    fn edit_crossfade(self: &Rc<Self>, queue: &str, name: &str, own: &Value, all: &Value) {
        let fades = Fade::choices(own);
        let (Some(fade), false) = (Fade::parse(own), fades.is_empty()) else {
            return self.fail(tr!("This server has no crossfade settings"));
        };
        let length = FadeLength::parse(all);
        let Some(chosen) = crossfade(&self.frame, name, &fades, fade, Fade::parse(all), length)
        else {
            return;
        };
        let failed = tr!("Cannot save the crossfade settings");
        // Only what changed: a new way of fading interrupts the music for a moment.
        if chosen.fade != fade {
            let args = json!({
                "queue_id": queue,
                "values": { "crossfade_mode": chosen.fade.id() },
            });
            self.send("config/player_queues/save", args, failed);
        }
        if let Some(seconds) = chosen.seconds
            && length.is_some_and(|l| l.seconds != seconds)
        {
            let args = json!({
                "domain": "player_queues",
                "values": { "crossfade_duration": seconds },
            });
            self.send("config/core/save", args, failed);
        }
    }

    pub fn set_repeat(self: &Rc<Self>, repeat: crate::model::Repeat) {
        self.queue_command(
            "player_queues/repeat",
            json!({ "repeat_mode": repeat.id() }),
            tr!("Cannot change repeat"),
        );
    }

    pub fn with_queue<T>(&self, read: impl FnOnce(&crate::model::Queue) -> T) -> Option<T> {
        let queue = self.queue_id()?;
        self.live.borrow().queues.get(&queue).map(read)
    }
}
