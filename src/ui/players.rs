//! The players page and what can be done with a player.

use std::rc::Rc;

use quiet_list::Select;
use serde_json::{Value, json};
use wxdragon::prelude::*;

use super::App;
use super::choosers::{Tick, one_of, some_of};
use super::commands as id;
use super::list::{List, Look, Row};
use crate::model::Player;

pub struct PlayersPage {
    pub panel: Panel,
    pub list: List,
}

impl PlayersPage {
    pub fn new(parent: &Panel) -> Self {
        let panel = Panel::builder(parent).build();
        let list = List::new(&panel, tr!("Players"), true);
        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        sizer.add(&list.panel, 1, SizerFlag::Expand, 0);
        panel.set_sizer(sizer, true);
        Self { panel, list }
    }

    pub fn bind(app: &Rc<App>) {
        let list = &app.players.list;
        list.show_pictures(app);
        let weak = Rc::downgrade(app);
        list.on_key_down(move |event| {
            let (Some(app), WindowEventData::Keyboard(key)) = (weak.upgrade(), event) else {
                return false;
            };
            if key.control_down() || key.shift_down() || key.alt_down() {
                return false;
            }
            match key.get_key_code() {
                Some(WXK_RETURN | WXK_NUMPAD_ENTER) => app.command(id::SELECT_PLAYER),
                Some(WXK_BACK) => app.command(id::BACK),
                _ => return false,
            }
            true
        });
        let weak = Rc::downgrade(app);
        list.on_activate(move || {
            if let Some(app) = weak.upgrade() {
                app.command(id::SELECT_PLAYER);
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
            let Some(player) = app.player_meant() else {
                return;
            };
            let items = app.player_items(Some(&player));
            let mut menu = Menu::builder().build();
            let add = |id, label: &str| {
                menu.append(id, label, "", ItemKind::Normal);
            };
            if items
                .name
                .as_ref()
                .is_some_and(|(_, controlled)| !controlled)
            {
                add(id::SELECT_PLAYER, &menu!("&Control this player\tEnter"));
            }
            add(id::PLAY_PAUSE, &menu!("&Play or pause\tSpace"));
            add(id::NEXT, &menu!("&Next track\tF9"));
            add(id::PREVIOUS, &menu!("P&revious track\tF7"));
            add(id::STOP, &menu!("&Stop\tShift+F8"));
            menu.append_separator();
            add(id::VOLUME_UP, &menu!("Volume &up\tCtrl+Up"));
            add(id::VOLUME_DOWN, &menu!("Volume &down\tCtrl+Down"));
            add(
                id::MUTE,
                &if player.muted {
                    menu!("Un&mute\tCtrl+M")
                } else {
                    menu!("&Mute\tCtrl+M")
                },
            );
            menu.append_separator();
            add(id::JOIN, &menu!("&Join another player…\tCtrl+J"));
            if items.can_leave {
                add(id::UNGROUP, &items.leave());
            }
            add(id::GROUP, &menu!("Players in the &group…\tCtrl+G"));
            menu.append_separator();
            if items.can_move {
                add(id::TRANSFER, tr!("Mo&ve the music to another player…"));
            }
            if items.can_bring {
                add(id::BRING, tr!("&Bring the music here…"));
            }
            add(id::SLEEP_TIMER, tr!("Sleep &timer…"));
            if items.on.is_some() {
                add(id::POWER, items.power());
            }
            app.players.list.popup_menu(&mut menu);
        });
    }
}

impl App {
    /// The player commands go to: the chosen one, else this computer, else whichever plays.
    pub fn selected(&self) -> Option<Player> {
        let live = self.live.borrow();
        let here = self.here_id();
        let shown = live.shown(here.as_deref());
        let chosen = self.config.borrow().selected_player.clone();
        let find = |id: &Option<String>| {
            id.as_ref()
                .and_then(|id| shown.iter().find(|p| p.id == *id))
        };
        find(&chosen)
            .or_else(|| find(&here))
            .or_else(|| {
                shown
                    .iter()
                    .find(|p| p.state == crate::model::PlayState::Playing)
            })
            .or_else(|| shown.first())
            .map(|p| (*p).clone())
    }

    /// This computer's player, once the server knows it.
    pub fn here(&self) -> Option<Player> {
        let id = self.client_id()?;
        self.live.borrow().here(&id).cloned()
    }

    pub fn here_id(&self) -> Option<String> {
        let id = self.client_id()?;
        self.live.borrow().here(&id).map(|p| p.id.clone())
    }

    /// The player a command is about: the row the user is on in the list of players, or the selected player.
    pub fn player_meant(&self) -> Option<Player> {
        let row = self
            .players
            .list
            .has_focus()
            .then(|| self.players.list.selected())
            .flatten();
        row.and_then(|id| self.live.borrow().players.get(&id).cloned())
            .or_else(|| self.selected())
    }

    pub fn select_player(self: &Rc<Self>, id: &str, say: bool) {
        self.config.borrow_mut().selected_player = Some(id.to_owned());
        self.unsaved.set(true);
        self.track.replace(None);
        self.refresh();
        if say && let Some(player) = self.selected() {
            self.speech
                .say(&tr!("Controlling {name}", name = player.name));
        }
    }

    pub fn select_next_player(self: &Rc<Self>) {
        let here = self.here_id();
        let ids: Vec<String> = self
            .live
            .borrow()
            .shown(here.as_deref())
            .into_iter()
            .map(|p| p.id.clone())
            .collect();
        let current = self
            .selected()
            .and_then(|p| ids.iter().position(|id| *id == p.id));
        match ids.get(current.map_or(0, |i| (i + 1) % ids.len())) {
            Some(next) => self.select_player(next, true),
            None => self.fail(tr!("No players")),
        }
    }

    pub fn refresh_players(&self) {
        let live = self.live.borrow();
        let (here, selected) = (self.here_id(), self.selected().map(|p| p.id));
        let rows = live.shown(here.as_deref());
        let rows = rows
            .into_iter()
            .map(|p| Row {
                key: p.id.clone(),
                label: live.describe(p, here.as_deref(), selected.as_deref()),
                cells: live.cells(p, here.as_deref(), selected.as_deref()),
                image: live.image(p).map(str::to_owned),
            })
            .collect();
        drop(live);
        let headings = [
            tr!("Player"),
            tr!("State"),
            tr!("Now playing"),
            tr!("Volume"),
            tr!("Group"),
        ];
        let look = Look::Table(headings.map(str::to_owned).into());
        self.players.list.update(look, rows, Select::Keep);
    }

    /// Sets the volume a user means: a group's all together, when `player` leads one.
    pub fn set_volume(self: &Rc<Self>, player: &Player, volume: u8) {
        let command = if player.is_group() {
            "players/cmd/group_volume"
        } else {
            "players/cmd/volume_set"
        };
        self.send(
            command,
            json!({ "player_id": player.id, "volume_level": volume.min(100) }),
            tr!("Cannot change the volume"),
        );
    }

    pub fn change_volume(self: &Rc<Self>, player: &Player, by: i16) {
        let Some(now) = player.shown_volume() else {
            return self.fail(&tr!("{name} has no volume control", name = player.name));
        };
        let volume = (i16::from(now) + by).clamp(0, 100) as u8;
        self.set_volume(player, volume);
        // Taken as done, so that the next press goes on from here before the server answers.
        if let Some(player) = self.live.borrow_mut().players.get_mut(&player.id) {
            if player.is_group() {
                player.group_volume = Some(volume);
            } else {
                player.volume = Some(volume);
            }
        }
        self.speech.say(&format!("{volume}%"));
        self.refresh();
    }

    pub fn toggle_mute(self: &Rc<Self>, player: &Player) {
        let muted = !player.muted;
        let command = if player.is_group() {
            "players/cmd/group_volume_mute"
        } else {
            "players/cmd/volume_mute"
        };
        self.send(
            command,
            json!({ "player_id": player.id, "muted": muted }),
            tr!("Cannot mute"),
        );
        if let Some(player) = self.live.borrow_mut().players.get_mut(&player.id) {
            player.muted = muted;
        }
        self.speech
            .say(if muted { tr!("Muted") } else { tr!("Unmuted") });
        self.refresh();
    }

    pub fn skip_seconds(self: &Rc<Self>, player: &Player, by: i64) {
        self.send(
            "players/cmd/skip",
            json!({ "player_id": player.id, "seconds": by }),
            tr!("Cannot move in the track"),
        );
    }

    /// What the menus say about `player`.
    pub fn player_items(&self, player: Option<&Player>) -> id::PlayerItems {
        let live = self.live.borrow();
        let selected = self.selected().map(|p| p.id);
        id::PlayerItems {
            name: player.map(|p| (p.name.clone(), selected.as_ref() == Some(&p.id))),
            joined_to: player
                .filter(|p| live.follows(p))
                .map(|p| live.leader(p).name.clone()),
            can_leave: player.is_some_and(|p| live.can_leave(p)),
            can_move: player.is_some_and(|p| {
                live.queue_of(p).is_some_and(|q| q.count > 0)
                    && !live.movable_to(p, None).is_empty()
            }),
            can_bring: player.is_some_and(|p| !live.bringable(p).is_empty()),
            on: player
                .filter(|p| p.can_power)
                .map(|p| p.powered != Some(false)),
        }
    }

    /// Asks which player `player` should play along with.
    pub fn join_dialog(self: &Rc<Self>, player: &Player) {
        let (targets, rows): (Vec<_>, Vec<_>) = {
            let live = self.live.borrow();
            live.joinable(player)
                .into_iter()
                .map(|p| ((p.id.clone(), p.name.clone()), live.brief(p)))
                .unzip()
        };
        if rows.is_empty() {
            let message = tr!(
                "There is no other player that {name} can join.",
                name = player.name
            );
            return super::dialogs::message(&self.frame, message, crate::APP_NAME);
        }
        let title = tr!("Join {name} to another player", name = player.name);
        let Some(i) = one_of(
            &self.frame,
            &title,
            tr!("&Play together with:"),
            tr!("&Join"),
            &rows,
            0,
        ) else {
            return;
        };
        let (target, name) = targets[i].clone();
        self.send_saying(
            "players/cmd/set_members",
            json!({ "target_player": target, "player_ids_to_add": [player.id] }),
            tr!("Cannot join it"),
            tr!("{name} joined {leader}", name = player.name, leader = name),
        );
    }

    pub fn leave_group(self: &Rc<Self>, player: &Player) {
        if !self.live.borrow().can_leave(player) {
            return self.fail(&tr!("{name} is not in a group", name = player.name));
        }
        let done = tr!("{name} left the group", name = player.name);
        self.send_saying(
            "players/cmd/ungroup",
            json!({ "player_id": player.id }),
            tr!("Cannot leave the group"),
            done,
        );
    }

    /// Asks which players are in the group of `player`, whether it leads it or joined it.
    pub fn group_dialog(self: &Rc<Self>, player: &Player) {
        let (leader, ids, rows) = {
            let live = self.live.borrow();
            let leader = live.leader(player);
            let (ids, rows): (Vec<_>, Vec<_>) = live
                .group_candidates(leader)
                .into_iter()
                .map(|p| {
                    let ticked = leader.members.contains(&p.id);
                    // Ticking one that is with others takes it from them, so it says so.
                    let label = if ticked {
                        p.name.clone()
                    } else {
                        live.brief(p)
                    };
                    (
                        p.id.clone(),
                        Tick {
                            label,
                            ticked,
                            fixed: leader.fixed_members.contains(&p.id),
                        },
                    )
                })
                .unzip();
            (leader.clone(), ids, rows)
        };
        if rows.is_empty() {
            let message = tr!(
                "There are no players that can play together with {name}.",
                name = leader.name
            );
            return super::dialogs::message(&self.frame, message, crate::APP_NAME);
        }
        let Some(ticked) = some_of(
            &self.frame,
            &tr!("Play together with {name}", name = leader.name),
            &rows,
        ) else {
            return;
        };
        let pick = |wanted: bool| -> Vec<&String> {
            let changed = ids
                .iter()
                .zip(&rows)
                .zip(&ticked)
                .filter(|((_, row), now)| row.ticked != **now);
            changed
                .filter(|(_, now)| **now == wanted)
                .map(|((id, _), _)| id)
                .collect()
        };
        let (add, remove) = (pick(true), pick(false));
        if !add.is_empty() || !remove.is_empty() {
            let args = json!({ "target_player": leader.id, "player_ids_to_add": add, "player_ids_to_remove": remove });
            self.send_saying(
                "players/cmd/set_members",
                args,
                tr!("Cannot group them"),
                tr!("Group changed").into(),
            );
        }
    }

    pub fn transfer_dialog(self: &Rc<Self>, player: &Player) {
        let Some(from) = self.live.borrow().queue_of(player).map(|q| q.id.clone()) else {
            return self.fail(tr!("Nothing to move"));
        };
        let here = self.here_id();
        let (targets, rows): (Vec<_>, Vec<_>) = {
            let live = self.live.borrow();
            let others = live.movable_to(player, here.as_deref()).into_iter();
            others
                .map(|p| ((p.id.clone(), p.name.clone()), live.brief(p)))
                .unzip()
        };
        if rows.is_empty() {
            return self.fail(tr!("There is no other player"));
        }
        let Some(i) = one_of(
            &self.frame,
            tr!("Move the music"),
            tr!("Move it &to:"),
            tr!("&Move"),
            &rows,
            0,
        ) else {
            return;
        };
        let (target, name) = &targets[i];
        self.move_music(&from, target, name);
    }

    /// Asks which player's music should go on playing on `player`.
    pub fn bring_dialog(self: &Rc<Self>, player: &Player) {
        let (queues, rows): (Vec<_>, Vec<_>) = {
            let live = self.live.borrow();
            live.bringable(player)
                .into_iter()
                .map(|(p, queue)| (queue.id.clone(), live.brief(p)))
                .unzip()
        };
        if rows.is_empty() {
            return self.fail(tr!("No other player has music to bring here"));
        }
        let title = tr!("Bring the music to {name}", name = player.name);
        let Some(i) = one_of(
            &self.frame,
            &title,
            tr!("Bring it &from:"),
            tr!("&Bring"),
            &rows,
            0,
        ) else {
            return;
        };
        self.move_music(&queues[i], &player.id, &player.name);
    }

    fn move_music(self: &Rc<Self>, queue: &str, target: &str, name: &str) {
        self.send_saying(
            "player_queues/transfer",
            json!({ "source_queue_id": queue, "target_queue_id": target }),
            tr!("Cannot move the music"),
            tr!("Moved to {name}", name),
        );
        self.select_player(target, false);
    }

    /// Sends a command, and says `done` once the server did it.
    fn send_saying(
        self: &Rc<Self>,
        command: &'static str,
        args: Value,
        failed: &'static str,
        done: String,
    ) {
        self.ask(command, args, move |app, answer| match answer {
            Ok(_) => app.speech.say(&done),
            Err(e) => {
                tracing::warn!("{command}: {e}");
                app.fail(&format!("{failed}: {e}"));
            }
        });
    }

    pub fn sleep_dialog(self: &Rc<Self>, player: &Player) {
        let label = tr!("Minutes until the music stops (0 for never):");
        let Some(minutes) = super::dialogs::number(&self.frame, tr!("Sleep timer"), label, 600, 30)
        else {
            return;
        };
        if minutes == 0 {
            self.send(
                "players/sleep_timer/clear",
                json!({ "player_id": player.id }),
                tr!("Cannot stop the timer"),
            );
            self.report(tr!("No sleep timer"));
        } else {
            let args = json!({ "player_id": player.id, "seconds": minutes * 60 });
            self.send("players/sleep_timer/set", args, tr!("Cannot set the timer"));
            self.report(&trn!(
                minutes as usize,
                "{name} stops in {n} minute",
                "{name} stops in {n} minutes",
                name = player.name
            ));
        }
    }
}
