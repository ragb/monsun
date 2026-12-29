//! What the server last said about its players and queues.

use std::collections::{BTreeMap, HashMap};

use serde_json::Value;

use crate::api::Event;
use crate::model::{Player, Queue};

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
            players: list(players).iter().filter_map(Player::parse).map(|p| (p.id.clone(), p)).collect(),
            queues: list(queues).iter().filter_map(Queue::parse).map(|q| (q.id.clone(), q)).collect(),
        }
    }

    pub fn apply(&mut self, event: &Event) -> Changed {
        let id = event.object_id.clone().unwrap_or_default();
        match event.name.as_str() {
            "player_added" | "player_updated" => {
                let Some(player) = Player::parse(&event.data) else { return Changed::Nothing };
                if self.players.get(&player.id) == Some(&player) {
                    return Changed::Nothing;
                }
                self.players.insert(player.id.clone(), player);
            }
            "player_removed" => {
                self.players.remove(&id);
            }
            "queue_added" | "queue_updated" => {
                let Some(queue) = Queue::parse(&event.data) else { return Changed::Nothing };
                self.queues.insert(queue.id.clone(), queue);
            }
            "queue_time_updated" => {
                let (Some(queue), Some(seconds)) = (self.queues.get_mut(&id), event.data.as_f64()) else {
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
        let mut players: Vec<&Player> =
            self.players.values().filter(|p| p.available && !p.hidden && !p.needs_setup).collect();
        players.sort_by_key(|p| (Some(p.id.as_str()) != here, p.name.to_lowercase()));
        players
    }

    /// The player this computer is, by its Sendspin ID.
    pub fn here(&self, client_id: &str) -> Option<&Player> {
        self.players.values().find(|p| p.id == client_id || p.protocols.iter().any(|id| id == client_id))
    }

    /// The player that decides what `player` plays: itself, or the one it follows.
    pub fn leader<'a>(&'a self, player: &'a Player) -> &'a Player {
        let id = player.synced_to.as_ref().or(player.active_group.as_ref());
        id.and_then(|id| self.players.get(id)).unwrap_or(player)
    }

    /// The queue `player` plays from, or `None` while it plays something else, such as Spotify Connect.
    pub fn queue_of(&self, player: &Player) -> Option<&Queue> {
        let leader = self.leader(player);
        match &leader.active_source {
            Some(source) if *source != leader.id => self.queues.get(source),
            _ => self.queues.get(&leader.id),
        }
    }

    /// A player as a row in the list of players.
    pub fn describe(&self, player: &Player, here: Option<&str>, selected: Option<&str>) -> String {
        let mut parts = vec![player.name.clone()];
        if Some(player.id.as_str()) == here {
            parts.push("this computer".into());
        }
        if Some(player.id.as_str()) == selected {
            parts.push("controlled now".into());
        }
        let off = player.can_power && player.powered == Some(false);
        parts.push(if off { "off".into() } else { player.state.word().to_owned() });
        if player.state != crate::model::PlayState::Idle
            && let Some(playing) = player.now_playing()
        {
            parts.push(playing);
        }
        if let Some(volume) = player.volume {
            parts.push(format!("volume {volume}%"));
        }
        if player.muted {
            parts.push("muted".into());
        }
        let name = |id: &String| self.players.get(id).map(|p| p.name.clone());
        if player.is_group() {
            let others: Vec<_> = player.members.iter().filter(|m| **m != player.id).filter_map(name).collect();
            parts.push(format!("grouped with {}", others.join(", ")));
        } else if let Some(leader) = player.synced_to.as_ref().or(player.active_group.as_ref()).and_then(name) {
            parts.push(format!("following {leader}"));
        }
        parts.join(", ")
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn live() -> Live {
        let player = |id: &str, name: &str, more: Value| {
            let mut p = json!({"player_id": id, "name": name, "available": true, "playback_state": "idle"});
            p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            p
        };
        Live::new(
            &json!([
                player("k", "Kitchen", json!({"playback_state": "playing", "volume_level": 40, "active_source": "k",
                    "group_members": ["k", "b"], "current_media": {"title": "Song", "artist": "Ana"}})),
                player("b", "Bathroom", json!({"synced_to": "k"})),
                player("pc", "Office", json!({"protocols": [{"protocol_id": "KEY"}], "active_source": "spotify"})),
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
        let names: Vec<_> = live.shown(Some("pc")).iter().map(|p| p.name.clone()).collect();
        assert_eq!(names, ["Office", "Bathroom", "Kitchen"]);
    }

    #[test]
    fn a_follower_plays_its_leaders_queue() {
        let live = live();
        assert_eq!(live.queue_of(&live.players["b"]).unwrap().id, "k");
        assert!(live.queue_of(&live.players["pc"]).is_none(), "another source has no queue");
    }

    #[test]
    fn players_describe_themselves() {
        let live = live();
        assert_eq!(
            live.describe(&live.players["k"], Some("pc"), Some("k")),
            "Kitchen, controlled now, playing, Song by Ana, volume 40%, grouped with Bathroom"
        );
        assert_eq!(live.describe(&live.players["b"], Some("pc"), Some("k")), "Bathroom, stopped, following Kitchen");
    }

    #[test]
    fn events_change_only_what_they_are_about() {
        let mut live = live();
        let event = |name: &str, id: &str, data| Event { name: name.into(), object_id: Some(id.into()), data };
        assert_eq!(live.apply(&event("queue_time_updated", "k", json!(12))), Changed::Nothing);
        assert_eq!(live.apply(&event("queue_items_updated", "k", json!({"queue_id": "k", "items": 9}))), Changed::QueueItems("k".into()));
        assert_eq!(live.queues["k"].count, 9);
        assert_eq!(live.apply(&event("player_removed", "b", Value::Null)), Changed::State);
        assert!(!live.players.contains_key("b"));
        assert_eq!(live.apply(&event("something_new", "", Value::Null)), Changed::Nothing);
    }
}
