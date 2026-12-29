//! Global hotkeys: what they can do, which keys they have, and the dialog to change them.

use std::collections::BTreeMap;

use wx_utils::shortcuts::{KeyChord, ShortcutModel, TabScope};

use crate::i18n::Marked;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    PlayPause,
    Stop,
    Previous,
    Next,
    VolumeUp,
    VolumeDown,
    Mute,
    WhatsPlaying,
    FavoritePlaying,
    NextPlayer,
    ShowWindow,
}

/// Which player a hotkey is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    ThisComputer,
    Selected,
}

pub type Hotkey = (Target, Act);

const COMMON: [(Act, &str, Marked); 9] = [
    (Act::PlayPause, "play_pause", mark!("Play or pause")),
    (Act::Stop, "stop", mark!("Stop")),
    (Act::Previous, "previous", mark!("Previous track")),
    (Act::Next, "next", mark!("Next track")),
    (Act::VolumeUp, "volume_up", mark!("Volume up")),
    (Act::VolumeDown, "volume_down", mark!("Volume down")),
    (Act::Mute, "mute", mark!("Mute or unmute")),
    (
        Act::WhatsPlaying,
        "whats_playing",
        mark!("Say what's playing"),
    ),
    (
        Act::FavoritePlaying,
        "favorite_playing",
        mark!("Add what's playing to favorites"),
    ),
];

fn actions(target: Target) -> Vec<(Act, &'static str, Marked)> {
    let own = match target {
        Target::ThisComputer => (Act::ShowWindow, "show_window", mark!("Show or hide Monsun")),
        Target::Selected => (
            Act::NextPlayer,
            "next_player",
            mark!("Control the next player"),
        ),
    };
    COMMON.into_iter().chain([own]).collect()
}

fn name(hotkey: Hotkey) -> String {
    let id = actions(hotkey.0)
        .into_iter()
        .find(|(act, ..)| *act == hotkey.1)
        .map_or("", |(_, id, _)| id);
    match hotkey.0 {
        Target::ThisComputer => format!("local.{id}"),
        Target::Selected => format!("selected.{id}"),
    }
}

/// Ctrl+Alt alone is AltGr on many keyboards and types characters, and with the arrows it moves
/// NVDA through tables. With Shift too it's nobody's.
fn default_chord(hotkey: Hotkey) -> Option<KeyChord> {
    let key = match hotkey {
        (Target::Selected, _) => return None,
        (_, Act::PlayPause) => "Space",
        (_, Act::Stop) => "End",
        (_, Act::Previous) => "PageUp",
        (_, Act::Next) => "PageDown",
        (_, Act::VolumeUp) => "Up",
        (_, Act::VolumeDown) => "Down",
        (_, Act::Mute) => "M",
        (_, Act::WhatsPlaying) => "W",
        (_, Act::ShowWindow) => "S",
        (_, Act::NextPlayer | Act::FavoritePlaying) => return None,
    };
    Some(KeyChord::new(true, true, true, key))
}

/// The hotkeys as the user has them: the defaults, with the changes that are in the settings.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Hotkeys(pub BTreeMap<String, String>);

impl Hotkeys {
    pub fn chord_of(&self, hotkey: Hotkey) -> Option<KeyChord> {
        match self.0.get(&name(hotkey)) {
            // Empty means the user wants none.
            Some(chord) => KeyChord::parse(chord),
            None => default_chord(hotkey),
        }
    }

    pub fn bindings(&self) -> Vec<(KeyChord, Hotkey)> {
        [Target::ThisComputer, Target::Selected]
            .into_iter()
            .flat_map(|target| {
                actions(target)
                    .into_iter()
                    .map(move |(act, ..)| (target, act))
            })
            .filter_map(|hotkey| Some((self.chord_of(hotkey)?, hotkey)))
            .collect()
    }
}

const fn target(tab: usize) -> Target {
    if tab == 0 {
        Target::ThisComputer
    } else {
        Target::Selected
    }
}

impl ShortcutModel for Hotkeys {
    type Action = Act;

    fn tabs(&self) -> Vec<String> {
        vec![tr!("This computer").into(), tr!("Selected player").into()]
    }

    fn tab_scope(&self, _tab: usize) -> TabScope {
        TabScope::Global
    }

    fn actions(&self, tab: usize) -> Vec<Act> {
        actions(target(tab))
            .into_iter()
            .map(|(act, ..)| act)
            .collect()
    }

    fn action_name(&self, action: Act) -> String {
        let all = actions(Target::ThisComputer)
            .into_iter()
            .chain(actions(Target::Selected));
        all.into_iter()
            .find(|(act, ..)| *act == action)
            .map_or("", |(.., label)| label.text())
            .to_owned()
    }

    fn chord(&self, tab: usize, action: Act) -> Option<KeyChord> {
        self.chord_of((target(tab), action))
    }

    fn set_chord(&mut self, tab: usize, action: Act, chord: Option<KeyChord>) {
        let hotkey = (target(tab), action);
        if chord == default_chord(hotkey) {
            self.0.remove(&name(hotkey));
        } else {
            self.0.insert(
                name(hotkey),
                chord.map(|c| c.to_shortcut_string()).unwrap_or_default(),
            );
        }
    }

    fn reset_action(&mut self, tab: usize, action: Act) {
        self.0.remove(&name((target(tab), action)));
    }

    fn reset_all(&mut self, tab: usize) {
        for (act, ..) in actions(target(tab)) {
            self.reset_action(tab, act);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_survive_being_saved() {
        let mut hotkeys = Hotkeys::default();
        let chord = KeyChord::new(true, false, true, "F9").with_win(true);
        hotkeys.set_chord(1, Act::Next, Some(chord.clone()));
        hotkeys.set_chord(0, Act::Stop, None);
        let loaded =
            Hotkeys(serde_json::from_str(&serde_json::to_string(&hotkeys.0).unwrap()).unwrap());
        assert_eq!(loaded.chord(1, Act::Next), Some(chord));
        assert_eq!(loaded.chord(0, Act::Stop), None);
        assert_eq!(
            loaded.chord(0, Act::Next),
            default_chord((Target::ThisComputer, Act::Next))
        );
        hotkeys.reset_all(0);
        assert!(hotkeys.chord(0, Act::Stop).is_some());
        assert!(
            hotkeys.chord(1, Act::Next).is_some(),
            "the other tab is left alone"
        );
    }

    #[test]
    fn no_two_defaults_share_a_key() {
        let bindings = Hotkeys::default().bindings();
        for (i, (chord, _)) in bindings.iter().enumerate() {
            assert!(
                bindings[i + 1..].iter().all(|(other, _)| other != chord),
                "{chord:?}"
            );
        }
        assert_eq!(bindings.len(), 9);
    }
}
