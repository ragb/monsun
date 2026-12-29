//! The players page and what can be done with a player.

use std::rc::Rc;

use quiet_list::{QuietList, Select};
use serde_json::json;
use wxdragon::prelude::*;

use super::App;
use super::choosers::{Tick, one_of, some_of};
use super::commands as id;
use crate::model::Player;

pub struct PlayersPage {
    pub panel: Panel,
    pub list: QuietList<String>,
}

impl PlayersPage {
    pub fn new(parent: &Panel) -> Self {
        let panel = Panel::builder(parent).build();
        let label = StaticText::builder(&panel).with_label("Players:").build();
        let list = QuietList::new(&panel, "Players");
        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        let gap = panel.from_dip_int(6);
        sizer.add(&label, 0, SizerFlag::All, gap);
        sizer.add(&list, 1, SizerFlag::Expand | SizerFlag::All, gap);
        panel.set_sizer(sizer, true);
        Self { panel, list }
    }

    pub fn bind(app: &Rc<App>) {
        let list = &app.players.list;
        let weak = Rc::downgrade(app);
        list.on_key_down(move |event| {
            let (Some(app), WindowEventData::Keyboard(key)) = (weak.upgrade(), event) else { return false };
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
            let Some(player) = app.player_meant() else { return };
            let mut menu = Menu::builder()
                .append_item(id::SELECT_PLAYER, "&Control this player\tEnter", "")
                .append_item(id::PLAY_PAUSE, "&Play or pause\tSpace", "")
                .append_item(id::NEXT, "&Next track\tF9", "")
                .append_item(id::PREVIOUS, "P&revious track\tF7", "")
                .append_item(id::STOP, "&Stop\tShift+F8", "")
                .append_separator()
                .append_item(id::VOLUME_UP, "Volume &up\tCtrl+Up", "")
                .append_item(id::VOLUME_DOWN, "Volume &down\tCtrl+Down", "")
                .append_item(id::MUTE, if player.muted { "Un&mute\tCtrl+M" } else { "&Mute\tCtrl+M" }, "")
                .append_separator()
                .append_item(id::GROUP, "&Group with other players…\tCtrl+G", "")
                .build();
            if player.is_group() || player.synced_to.is_some() || player.active_group.is_some() {
                menu.append(id::UNGROUP, "&Leave the group", "", ItemKind::Normal);
            }
            menu.append(id::TRANSFER, "Mo&ve the music to another player…", "", ItemKind::Normal);
            menu.append(id::SLEEP_TIMER, "Sleep &timer…", "", ItemKind::Normal);
            if player.can_power {
                let label = if player.powered == Some(false) { "Turn &on" } else { "Turn &off" };
                menu.append(id::POWER, label, "", ItemKind::Normal);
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
        let find = |id: &Option<String>| id.as_ref().and_then(|id| shown.iter().find(|p| p.id == *id));
        find(&chosen)
            .or_else(|| find(&here))
            .or_else(|| shown.iter().find(|p| p.state == crate::model::PlayState::Playing))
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
        let row = self.players.list.has_focus().then(|| self.players.list.selected()).flatten();
        row.and_then(|id| self.live.borrow().players.get(&id).cloned()).or_else(|| self.selected())
    }

    pub fn select_player(self: &Rc<Self>, id: &str, say: bool) {
        self.config.borrow_mut().selected_player = Some(id.to_owned());
        self.unsaved.set(true);
        self.track.replace(None);
        self.refresh();
        if say && let Some(player) = self.selected() {
            self.speech.say(&format!("Controlling {}", player.name));
        }
    }

    pub fn select_next_player(self: &Rc<Self>) {
        let here = self.here_id();
        let ids: Vec<String> =
            self.live.borrow().shown(here.as_deref()).into_iter().map(|p| p.id.clone()).collect();
        let current = self.selected().and_then(|p| ids.iter().position(|id| *id == p.id));
        match ids.get(current.map_or(0, |i| (i + 1) % ids.len())) {
            Some(next) => self.select_player(next, true),
            None => self.report("No players"),
        }
    }

    pub fn refresh_players(&self) {
        let live = self.live.borrow();
        let (here, selected) = (self.here_id(), self.selected().map(|p| p.id));
        let rows = live.shown(here.as_deref());
        let rows =
            rows.into_iter().map(|p| (p.id.clone(), live.describe(p, here.as_deref(), selected.as_deref()))).collect();
        drop(live);
        self.players.list.update_labelled(rows, Select::Keep);
    }

    /// Sets the volume a user means: a group's all together, when `player` leads one.
    pub fn set_volume(self: &Rc<Self>, player: &Player, volume: u8) {
        let command = if player.is_group() { "players/cmd/group_volume" } else { "players/cmd/volume_set" };
        self.send(
            command,
            json!({ "player_id": player.id, "volume_level": volume.min(100) }),
            "Cannot change the volume",
        );
    }

    pub fn change_volume(self: &Rc<Self>, player: &Player, by: i16) {
        let Some(now) = player.shown_volume() else {
            return self.report(&format!("{} has no volume control", player.name));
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
        let command = if player.is_group() { "players/cmd/group_volume_mute" } else { "players/cmd/volume_mute" };
        self.send(command, json!({ "player_id": player.id, "muted": muted }), "Cannot mute");
        if let Some(player) = self.live.borrow_mut().players.get_mut(&player.id) {
            player.muted = muted;
        }
        self.speech.say(if muted { "Muted" } else { "Unmuted" });
        self.refresh();
    }

    pub fn skip_seconds(self: &Rc<Self>, player: &Player, by: i64) {
        self.send("players/cmd/skip", json!({ "player_id": player.id, "seconds": by }), "Cannot move in the track");
    }

    pub fn group_dialog(self: &Rc<Self>, player: &Player) {
        let (names, rows) = {
            let live = self.live.borrow();
            let is_member = |id: &String| player.members.contains(id);
            let mut others: Vec<&Player> = live
                .players
                .values()
                .filter(|p| p.id != player.id && (is_member(&p.id) || (p.available && player.can_group_with.contains(&p.id))))
                .collect();
            others.sort_by_key(|p| p.name.to_lowercase());
            let rows: Vec<Tick> = others
                .iter()
                .map(|p| Tick {
                    label: p.name.clone(),
                    ticked: is_member(&p.id),
                    fixed: player.fixed_members.contains(&p.id),
                })
                .collect();
            (others.iter().map(|p| p.id.clone()).collect::<Vec<_>>(), rows)
        };
        if rows.is_empty() {
            super::dialogs::message(
                &self.frame,
                format!("There are no players that can play together with {}.", player.name),
                crate::APP_NAME,
            );
            return;
        }
        let Some(ticked) = some_of(&self.frame, &format!("Play together with {}", player.name), &rows) else { return };
        let pick = |wanted: bool| -> Vec<&String> {
            let changed = names.iter().zip(&rows).zip(&ticked).filter(|((_, row), now)| row.ticked != **now);
            changed.filter(|(_, now)| **now == wanted).map(|((id, _), _)| id).collect()
        };
        let (add, remove) = (pick(true), pick(false));
        if !add.is_empty() || !remove.is_empty() {
            let args = json!({ "target_player": player.id, "player_ids_to_add": add, "player_ids_to_remove": remove });
            self.send("players/cmd/set_members", args, "Cannot group them");
        }
    }

    pub fn transfer_dialog(self: &Rc<Self>, player: &Player) {
        let Some(from) = self.live.borrow().queue_of(player).map(|q| q.id.clone()) else {
            return self.report("Nothing to move");
        };
        let here = self.here_id();
        let live = self.live.borrow();
        let others: Vec<(String, String)> = live
            .shown(here.as_deref())
            .into_iter()
            .filter(|p| live.leader(p).id != live.leader(player).id)
            .map(|p| (p.id.clone(), p.name.clone()))
            .collect();
        drop(live);
        if others.is_empty() {
            return self.report("There is no other player");
        }
        let names: Vec<String> = others.iter().map(|(_, name)| name.clone()).collect();
        let Some(i) = one_of(&self.frame, "Move the music", "Move it &to:", "&Move", &names, 0) else { return };
        let (target, name) = others[i].clone();
        self.send(
            "player_queues/transfer",
            json!({ "source_queue_id": from, "target_queue_id": target }),
            "Cannot move the music",
        );
        self.select_player(&target, false);
        self.speech.say(&format!("Moved to {name}"));
    }

    pub fn sleep_dialog(self: &Rc<Self>, player: &Player) {
        let label = "&Minutes until the music stops (0 for never):";
        let Some(minutes) = super::dialogs::number(&self.frame, "Sleep timer", label, 600, 30) else { return };
        if minutes == 0 {
            self.send("players/sleep_timer/clear", json!({ "player_id": player.id }), "Cannot stop the timer");
            self.report("No sleep timer");
        } else {
            let args = json!({ "player_id": player.id, "seconds": minutes * 60 });
            self.send("players/sleep_timer/set", args, "Cannot set the timer");
            self.report(&format!("{} stops in {minutes} minutes", player.name));
        }
    }
}
