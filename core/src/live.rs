//! What the server last said about its players and queues.

use std::collections::{BTreeMap, HashMap};

use serde_json::Value;

use crate::api::Event;
use crate::model::{PlayState, Player, Queue};

#[derive(Default)]
pub struct Live {
    pub players: BTreeMap<String, Player>,
    pub queues: HashMap<String, Queue>,
}

/// What an event changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Changed {
    Nothing,
    State,
    /// The items of the queue with this ID.
    QueueItems(String),
}

impl Live {
    pub fn new(players: &Value, queues: &Value) -> Self {
        let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
        Self {
            players: list(players)
                .iter()
                .filter_map(Player::parse)
                .map(|p| (p.id.clone(), p))
                .collect(),
            queues: list(queues)
                .iter()
                .filter_map(Queue::parse)
                .map(|q| (q.id.clone(), q))
                .collect(),
        }
    }

    pub fn apply(&mut self, event: &Event) -> Changed {
        let id = event.object_id.clone().unwrap_or_default();
        match event.name.as_str() {
            "player_added" | "player_updated" => {
                let Some(player) = Player::parse(&event.data) else {
                    return Changed::Nothing;
                };
                if self.players.get(&player.id) == Some(&player) {
                    return Changed::Nothing;
                }
                self.players.insert(player.id.clone(), player);
            }
            "player_removed" => {
                self.players.remove(&id);
            }
            "queue_added" | "queue_updated" => {
                let Some(queue) = Queue::parse(&event.data) else {
                    return Changed::Nothing;
                };
                self.queues.insert(queue.id.clone(), queue);
            }
            "queue_time_updated" => {
                let (Some(queue), Some(seconds)) = (self.queues.get_mut(&id), event.data.as_f64())
                else {
                    return Changed::Nothing;
                };
                queue.set_elapsed(seconds);
                return Changed::Nothing;
            }
            "queue_items_updated" => {
                if let Some(queue) = Queue::parse(&event.data) {
                    self.queues.insert(queue.id.clone(), queue);
                }
                return Changed::QueueItems(id);
            }
            _ => return Changed::Nothing,
        }
        Changed::State
    }

    /// The players to show, this computer's first.
    pub fn shown(&self, here: Option<&str>) -> Vec<&Player> {
        let mut players: Vec<&Player> = self
            .players
            .values()
            .filter(|p| p.available && !p.hidden && !p.needs_setup)
            .collect();
        players.sort_by_key(|p| (Some(p.id.as_str()) != here, p.name.to_lowercase()));
        players
    }

    /// The player this computer is, by its Sendspin ID.
    pub fn here(&self, client_id: &str) -> Option<&Player> {
        self.players
            .values()
            .find(|p| p.id == client_id || p.protocols.iter().any(|id| id == client_id))
    }

    /// The player that decides what `player` plays: itself, or the one it follows.
    pub fn leader<'a>(&'a self, player: &'a Player) -> &'a Player {
        let id = player.synced_to.as_ref().or(player.active_group.as_ref());
        id.and_then(|id| self.players.get(id)).unwrap_or(player)
    }

    /// Whether `player` joined another one, whose music it plays.
    pub fn follows(&self, player: &Player) -> bool {
        self.leader(player).id != player.id
    }

    /// Whether `player` can be taken out of a group.
    pub fn can_leave(&self, player: &Player) -> bool {
        !player.is_permanent_group && (player.is_group() || self.follows(player))
    }

    /// The players that `player` can join, the playing ones first.
    pub fn joinable(&self, player: &Player) -> Vec<&Player> {
        let now = &self.leader(player).id;
        let mut targets: Vec<&Player> = self
            .shown(None)
            .into_iter()
            .filter(|p| {
                p.id != player.id
                    && p.id != *now
                    && !self.follows(p)
                    && p.can_group_with.contains(&player.id)
            })
            .collect();
        targets.sort_by_key(|p| p.state != PlayState::Playing);
        targets
    }

    /// The players that are or can be in the group that `leader` leads.
    pub fn group_candidates(&self, leader: &Player) -> Vec<&Player> {
        let can_add = |p: &Player| {
            p.available && !p.is_permanent_group && leader.can_group_with.contains(&p.id)
        };
        let mut others: Vec<&Player> = self
            .players
            .values()
            .filter(|p| p.id != leader.id && (leader.members.contains(&p.id) || can_add(p)))
            .collect();
        others.sort_by_key(|p| p.name.to_lowercase());
        others
    }

    /// The players whose music can be moved to `player`, each with its queue.
    pub fn bringable(&self, player: &Player) -> Vec<(&Player, &Queue)> {
        if self.follows(player) {
            return Vec::new();
        }
        let others = self
            .shown(None)
            .into_iter()
            .filter(|p| p.id != player.id && !self.follows(p));
        let mut others: Vec<_> = others
            .filter_map(|p| {
                Some((
                    p,
                    self.queue_of(p)
                        .filter(|q| q.count > 0 && q.id != player.id)?,
                ))
            })
            .collect();
        others.sort_by_key(|(p, _)| p.state != PlayState::Playing);
        others
    }

    /// The players that the music of `player` can move to.
    pub fn movable_to(&self, player: &Player, here: Option<&str>) -> Vec<&Player> {
        let now = &self.leader(player).id;
        self.shown(here)
            .into_iter()
            .filter(|p| p.id != *now && !self.follows(p))
            .collect()
    }

    /// "Kitchen, playing Song by Ana, grouped with Bathroom", to choose a player by.
    pub fn brief(&self, player: &Player) -> String {
        let state = match (player.state, player.now_playing()) {
            (PlayState::Playing, Some(what)) => tr!("playing {what}", what),
            (PlayState::Paused, Some(what)) => tr!("paused {what}", what),
            (state, _) => state.word().to_owned(),
        };
        let mut text = format!("{}, {state}", player.name);
        if let Some(others) = self.grouped_with(player) {
            text.push_str(&format!(", {others}"));
        }
        text
    }

    /// "grouped with Bathroom" for the player that leads, "joined to Kitchen" for one that follows.
    fn grouped_with(&self, player: &Player) -> Option<String> {
        if self.follows(player) {
            return Some(tr!("joined to {leader}", leader = self.leader(player).name));
        }
        let others = player.members.iter().filter(|m| **m != player.id);
        let others: Vec<_> = others
            .filter_map(|id| self.players.get(id))
            .map(|p| p.name.as_str())
            .collect();
        (!others.is_empty()).then(|| tr!("grouped with {others}", others = others.join(", ")))
    }

    /// The queue `player` plays from, or `None` while it plays something else, such as Spotify Connect.
    pub fn queue_of(&self, player: &Player) -> Option<&Queue> {
        let leader = self.leader(player);
        match &leader.active_source {
            Some(source) if *source != leader.id => self.queues.get(source),
            _ => self.queues.get(&leader.id),
        }
    }

    /// The picture of what `player` plays, or is paused at.
    pub fn image(&self, player: &Player) -> Option<&str> {
        let busy = self.leader(player).state != PlayState::Idle;
        self.queue_of(player).filter(|_| busy)?.image.as_deref()
    }

    /// How far `player` is, how long the track is if it's known, and how fast it plays.
    pub fn position(&self, player: &Player) -> (f64, Option<f64>, f64) {
        let leader = self.leader(player);
        match self.queue_of(player) {
            Some(queue) if queue.current_item_id.is_some() => (
                queue.position.seconds(queue.state),
                queue.seconds.or(leader.seconds),
                queue.position.speed(),
            ),
            _ => (
                leader.position.seconds(leader.state),
                leader.seconds,
                leader.position.speed(),
            ),
        }
    }

    /// A player as a row in the list of players.
    /// The same as [`Self::describe`], in the columns of a table: name, state, what's playing,
    /// volume, and who with.
    pub fn cells(
        &self,
        player: &Player,
        here: Option<&str>,
        selected: Option<&str>,
    ) -> Vec<String> {
        let id = Some(player.id.as_str());
        let mut name = vec![player.name.as_str()];
        name.extend((id == here).then(|| tr!("this computer")));
        name.extend((id == selected).then(|| tr!("controlled now")));
        let off = player.can_power && player.powered == Some(false);
        let state = if off { tr!("off") } else { player.state.word() };
        let playing = player.now_playing();
        let playing = playing.filter(|_| player.state != PlayState::Idle);
        let mut volume: Vec<_> = player.volume.map(|v| format!("{v}%")).into_iter().collect();
        volume.extend(player.muted.then(|| tr!("muted").to_owned()));
        let with: Vec<_> = self.grouped_with(player).into_iter().collect();
        vec![
            name.join(", "),
            state.to_owned(),
            playing.unwrap_or_default(),
            volume.join(", "),
            with.join(", "),
        ]
    }

    pub fn describe(&self, player: &Player, here: Option<&str>, selected: Option<&str>) -> String {
        let mut parts = vec![player.name.clone()];
        if Some(player.id.as_str()) == here {
            parts.push(tr!("this computer").into());
        }
        if Some(player.id.as_str()) == selected {
            parts.push(tr!("controlled now").into());
        }
        let off = player.can_power && player.powered == Some(false);
        parts.push(if off {
            tr!("off").into()
        } else {
            player.state.word().to_owned()
        });
        if player.state != PlayState::Idle
            && let Some(playing) = player.now_playing()
        {
            parts.push(playing);
        }
        if let Some(volume) = player.volume {
            parts.push(tr!("volume {volume}%", volume));
        }
        if player.muted {
            parts.push(tr!("muted").into());
        }
        parts.extend(self.grouped_with(player));
        parts.join(", ")
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn live() -> Live {
        let player = |id: &str, name: &str, more: Value| {
            let mut p =
                json!({"player_id": id, "name": name, "available": true, "playback_state": "idle"});
            p.as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            p
        };
        Live::new(
            &json!([
                player(
                    "k",
                    "Kitchen",
                    json!({"playback_state": "playing", "volume_level": 40, "active_source": "k",
                    "group_members": ["k", "b"], "current_media": {"title": "Song", "artist": "Ana"}})
                ),
                player("b", "Bathroom", json!({"synced_to": "k"})),
                player(
                    "pc",
                    "Office",
                    json!({"protocols": [{"protocol_id": "KEY"}], "active_source": "spotify"})
                ),
                player("h", "Hidden", json!({"hide_in_ui": true})),
            ]),
            &json!([{"queue_id": "k", "items": 3}, {"queue_id": "pc", "items": 0}]),
        )
    }

    #[test]
    fn this_computer_is_found_and_comes_first() {
        let live = live();
        assert_eq!(live.here("KEY").unwrap().id, "pc");
        assert!(live.here("other").is_none());
        let names: Vec<_> = live
            .shown(Some("pc"))
            .iter()
            .map(|p| p.name.clone())
            .collect();
        assert_eq!(names, ["Office", "Bathroom", "Kitchen"]);
    }

    #[test]
    fn a_follower_plays_its_leaders_queue() {
        let live = live();
        assert_eq!(live.queue_of(&live.players["b"]).unwrap().id, "k");
        assert!(
            live.queue_of(&live.players["pc"]).is_none(),
            "another source has no queue"
        );
    }

    #[test]
    fn players_describe_themselves() {
        let live = live();
        assert_eq!(
            live.describe(&live.players["k"], Some("pc"), Some("k")),
            "Kitchen, controlled now, playing, Song by Ana, volume 40%, grouped with Bathroom"
        );
        assert_eq!(
            live.describe(&live.players["b"], Some("pc"), Some("k")),
            "Bathroom, stopped, joined to Kitchen"
        );
    }

    #[test]
    fn players_join_and_leave() {
        let player = |id: &str, more: Value| {
            let mut p = json!({"player_id": id, "name": id, "available": true, "playback_state": "idle",
                "can_group_with": ["a", "b", "c", "d", "g"]});
            p.as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            p
        };
        let live = Live::new(
            &json!([
                player("a", json!({})),
                player("b", json!({"synced_to": "c"})),
                player(
                    "c",
                    json!({"playback_state": "playing", "group_members": ["c", "b"]})
                ),
                player("d", json!({"can_group_with": []})),
                player(
                    "g",
                    json!({"type": "group", "group_members": ["d"], "can_group_with": []})
                ),
            ]),
            &json!([{"queue_id": "a", "items": 0}, {"queue_id": "c", "items": 2}, {"queue_id": "d", "items": 1}]),
        );
        let ids = |players: Vec<&Player>| players.iter().map(|p| p.id.clone()).collect::<Vec<_>>();
        let p = |id: &str| &live.players[id];
        assert_eq!(
            ids(live.joinable(p("a"))),
            ["c"],
            "not b, which follows, nor d, which can't"
        );
        assert_eq!(
            ids(live.joinable(p("d"))),
            ["c", "a"],
            "the playing one first"
        );
        assert_eq!(ids(live.joinable(p("b"))), ["a"], "not the one it's with");
        assert_eq!(
            ids(live.group_candidates(p("c"))),
            ["a", "b", "d"],
            "no permanent groups"
        );
        assert_eq!(
            ["a", "b", "c", "d", "g"].map(|id| live.can_leave(p(id))),
            [false, true, true, false, false]
        );
        assert_eq!(
            live.bringable(p("a"))
                .iter()
                .map(|(p, _)| p.id.as_str())
                .collect::<Vec<_>>(),
            ["c", "d"]
        );
        assert!(live.bringable(p("b")).is_empty(), "it plays what c does");
        assert_eq!(ids(live.movable_to(p("b"), None)), ["a", "d", "g"]);
        assert_eq!(live.brief(p("c")), "c, playing, grouped with b");
    }

    #[test]
    fn events_change_only_what_they_are_about() {
        let mut live = live();
        let event = |name: &str, id: &str, data| Event {
            name: name.into(),
            object_id: Some(id.into()),
            data,
        };
        assert_eq!(
            live.apply(&event("queue_time_updated", "k", json!(12))),
            Changed::Nothing
        );
        assert_eq!(
            live.apply(&event(
                "queue_items_updated",
                "k",
                json!({"queue_id": "k", "items": 9})
            )),
            Changed::QueueItems("k".into())
        );
        assert_eq!(live.queues["k"].count, 9);
        assert_eq!(
            live.apply(&event("player_removed", "b", Value::Null)),
            Changed::State
        );
        assert!(!live.players.contains_key("b"));
        assert_eq!(
            live.apply(&event("something_new", "", Value::Null)),
            Changed::Nothing
        );
    }
}
