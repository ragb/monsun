//! Every command, and the menu bar that lists them all with their keys.

use wxdragon::prelude::*;

wx_utils::seq_ids!(6100 =>
    SIGN_IN, SIGN_OUT, _SETTINGS, _HOTKEYS, HIDE, _EXIT, SHOW,
    OPEN, PLAY, _PLAY_FROM_HERE, _PLAY_REPLACE, PLAY_NEXT, ADD_TO_QUEUE, START_RADIO,
    FAVORITE, IN_LIBRARY, ADD_TO_PLAYLIST, REMOVE_FROM_PLAYLIST, GO_TO_ARTIST, GO_TO_ALBUM, SIMILAR,
    SEARCH, BACK, REFRESH,
    QUEUE_REMOVE, QUEUE_UP, QUEUE_DOWN, QUEUE_CLEAR, QUEUE_SAVE, SHUFFLE, REPEAT_OFF, REPEAT_ONE, REPEAT_ALL, AUTOPLAY,
    PLAY_PAUSE, STOP, PREVIOUS, NEXT, REWIND, FORWARD, VOLUME_UP, VOLUME_DOWN, MUTE, WHATS_PLAYING,
    SELECT_PLAYER, NEXT_PLAYER, GROUP, UNGROUP, TRANSFER, POWER, SLEEP_TIMER, _PLAY_HERE,
    PAGE_MUSIC, PAGE_QUEUE, PAGE_PLAYERS, NEXT_PANE,
    OPEN_LOGS, _ABOUT, HOME, PLAYER_WINDOW, SORT,
    FILTER, MOVE_UP, MOVE_DOWN, RENAME, MARK_PLAYED, HIDE_PLAYED, SPEED, JOIN, BRING, FAVORITE_PLAYING,
);

// wxWidgets' own IDs for these, by which it puts them in the app menu on macOS, where they
// belong; elsewhere they are like any other.
pub const SETTINGS: Id = 5022; // wxID_PREFERENCES
pub const EXIT: Id = ID_EXIT;
pub const ABOUT: Id = ID_ABOUT;

/// Puts "Sign in" at the top of the File menu or, when `user` is signed in, "Sign out".
pub fn show_account(menu_bar: &MenuBar, user: Option<&str>) {
    let Some(file) = menu_bar.get_menu(0) else {
        return;
    };
    let (id, other, label) = match user {
        None => (SIGN_IN, SIGN_OUT, "Sign &in…".to_owned()),
        Some("") => (SIGN_OUT, SIGN_IN, "Sign &out…".to_owned()),
        Some(user) => (
            SIGN_OUT,
            SIGN_IN,
            format!("Sign &out {}…", user.replace('&', "&&")),
        ),
    };
    if menu_bar.find_item(other).is_some() {
        file.delete(other);
    }
    match menu_bar.find_item(id) {
        Some(item) if item.get_label() != label => item.set_label(&label),
        Some(_) => {}
        None => {
            file.insert(
                0,
                id,
                &label,
                "Your Music Assistant account",
                ItemKind::Normal,
            );
        }
    }
}

/// What the player commands say and whether they can be used, for the player they are about.
pub struct PlayerItems {
    /// Its name, and whether it's the one controlled now.
    pub name: Option<(String, bool)>,
    /// The player it joined.
    pub joined_to: Option<String>,
    pub can_leave: bool,
    pub can_move: bool,
    pub can_bring: bool,
    /// Whether it's on, if it can be turned on and off.
    pub on: Option<bool>,
}

impl PlayerItems {
    pub fn control(&self) -> String {
        match &self.name {
            // An ampersand in a name is not an access key.
            Some((name, false)) => format!("&Control {}", name.replace('&', "&&")),
            Some((name, true)) => format!("&Controlling {}", name.replace('&', "&&")),
            None => "&Control this player".into(),
        }
    }

    pub fn leave(&self) -> String {
        match &self.joined_to {
            Some(leader) => format!("&Leave {}", leader.replace('&', "&&")),
            None => "&Leave the group".into(),
        }
    }

    pub fn power(&self) -> &'static str {
        match self.on {
            Some(true) => "Turn &off",
            Some(false) => "Turn &on",
            None => "Turn &on or off",
        }
    }

    /// Items with keys stay enabled: they say why they can't be used, where a disabled one's key does nothing.
    pub fn show(&self, menu_bar: &MenuBar) {
        let set = |id, label: &str, enabled: bool| {
            let Some(item) = menu_bar.find_item(id) else {
                return;
            };
            if item.get_label() != label {
                item.set_label(label);
            }
            if item.is_enabled() != enabled {
                item.enable(enabled);
            }
        };
        set(
            SELECT_PLAYER,
            &self.control(),
            self.name
                .as_ref()
                .is_some_and(|(_, controlled)| !controlled),
        );
        set(UNGROUP, &self.leave(), self.can_leave);
        set(
            TRANSFER,
            "&Move the music to another player…",
            self.can_move,
        );
        set(BRING, "&Bring the music here…", self.can_bring);
        set(POWER, self.power(), self.on.is_some());
    }
}

pub fn menu_bar() -> MenuBar {
    let file = Menu::builder()
        .append_item(
            SETTINGS,
            "&Preferences…\tCtrl+,",
            "The player on this computer, hotkeys and more",
        )
        .append_separator()
        .append_item(
            HIDE,
            if cfg!(windows) {
                "Hide to the &notification area\tCtrl+W"
            } else {
                "Hide to the &menu bar\tCtrl+W"
            },
            "Close the window and keep playing",
        )
        .append_item(
            EXIT,
            "E&xit\tCtrl+Q",
            "Stop the player on this computer and quit",
        )
        .build();
    let item = Menu::builder()
        .append_item(PLAY, "&Play\tCtrl+Enter", "Play it now")
        .append_item(
            PLAY_NEXT,
            "Play &next\tCtrl+Shift+Enter",
            "Play it after the current track",
        )
        .append_item(
            ADD_TO_QUEUE,
            "Add to the &queue\tShift+Enter",
            "Play it after everything else",
        )
        .append_item(START_RADIO, "Start a &radio from it", "Play music like it")
        .append_separator()
        .append_item(FAVORITE, "Add to or remove from &favorites\tCtrl+D", "")
        .append_item(IN_LIBRARY, "Add to or remove from the &library", "")
        .append_item(ADD_TO_PLAYLIST, "Add to a play&list…\tCtrl+L", "")
        .append_item(
            MARK_PLAYED,
            "Mark as pla&yed or unplayed",
            "For podcast episodes and audiobooks",
        )
        .append_separator()
        .append_item(GO_TO_ARTIST, "Go to the &artist", "")
        .append_item(GO_TO_ALBUM, "Go to the al&bum", "")
        .build();
    let playback = Menu::builder()
        .append_item(PLAY_PAUSE, "&Play or pause\tF8", "")
        .append_item(STOP, "&Stop\tShift+F8", "")
        .append_item(PREVIOUS, "P&revious track\tF7", "")
        .append_item(NEXT, "&Next track\tF9", "")
        .append_item(REWIND, "Skip &back\tShift+F7", "")
        .append_item(FORWARD, "Skip &forward\tShift+F9", "")
        .append_item(SPEED, "Spee&d…", "For podcasts and audiobooks")
        .append_separator()
        .append_item(VOLUME_UP, "Volume &up\tCtrl+Up", "")
        .append_item(VOLUME_DOWN, "Volume &down\tCtrl+Down", "")
        .append_item(MUTE, "&Mute or unmute\tCtrl+M", "")
        .append_separator()
        .append_item(WHATS_PLAYING, "Say &what's playing\tCtrl+T", "")
        .append_item(
            FAVORITE_PLAYING,
            "Add what's playing to fa&vorites\tCtrl+Shift+D",
            "On the radio, the song that is on",
        )
        .build();
    let queue = Menu::builder()
        .append_check_item(
            SHUFFLE,
            "&Shuffle\tCtrl+H",
            "Play the queue in random order",
        )
        .append_radio_item(REPEAT_OFF, "Repeat &off", "")
        .append_radio_item(REPEAT_ONE, "Repeat this &track", "")
        .append_radio_item(REPEAT_ALL, "Repeat the whole &queue", "")
        .append_check_item(AUTOPLAY, "&Keep playing similar music at the end", "")
        .append_separator()
        .append_item(
            QUEUE_REMOVE,
            "&Remove the selected track",
            "Delete in the queue",
        )
        .append_item(
            QUEUE_UP,
            "Move the selected track &up",
            "Alt+Up in the queue",
        )
        .append_item(
            QUEUE_DOWN,
            "Move the selected track &down",
            "Alt+Down in the queue",
        )
        .append_separator()
        .append_item(QUEUE_SAVE, "Save as a &playlist…", "")
        .append_item(QUEUE_CLEAR, "&Clear the queue", "")
        .build();
    let players = Menu::builder()
        .append_item(
            SELECT_PLAYER,
            "&Control this player",
            "Send play, volume and the rest to it",
        )
        .append_item(NEXT_PLAYER, "Control the &next player\tCtrl+P", "")
        .append_separator()
        .append_item(
            JOIN,
            "&Join another player…\tCtrl+J",
            "Play the same as another player, together with it",
        )
        .append_item(
            UNGROUP,
            "&Leave the group",
            "Stop playing together. The others go on",
        )
        .append_item(
            GROUP,
            "&Players in the group…\tCtrl+G",
            "Choose which players play together",
        )
        .append_separator()
        .append_item(
            TRANSFER,
            "&Move the music to another player…",
            "Go on playing somewhere else",
        )
        .append_item(
            BRING,
            "&Bring the music here…",
            "Go on playing here what another player plays",
        )
        .append_separator()
        .append_item(SLEEP_TIMER, "&Sleep timer…", "Stop after some time")
        .append_item(POWER, "Turn &on or off", "")
        .build();
    let view = Menu::builder()
        .append_item(
            HOME,
            "S&tart\tAlt+Home",
            "Music to go on with, your library, and recommendations",
        )
        .append_item(PAGE_MUSIC, "&Music\tCtrl+1", "")
        .append_item(PAGE_QUEUE, "&Queue\tCtrl+2", "")
        .append_item(PAGE_PLAYERS, "&Players\tCtrl+3", "")
        .append_item(
            PLAYER_WINDOW,
            "Player &controls…\tCtrl+4",
            "Position, volume, shuffle and repeat",
        )
        .append_separator()
        .append_item(SEARCH, "&Search\tCtrl+F", "")
        .append_item(
            BACK,
            "&Back\tAlt+Left",
            "Back to where you were. Backspace in the list",
        )
        .append_item(
            FILTER,
            "&Filter the list…\tCtrl+Shift+F",
            "Show only the rows with some text",
        )
        .append_item(SORT, "S&ort by…\tCtrl+Shift+S", "The order of the list")
        .append_check_item(HIDE_PLAYED, "&Hide played episodes", "In podcasts")
        .append_item(REFRESH, "&Refresh\tF5", "")
        .append_item(
            NEXT_PANE,
            "Move to the next &area\tF6",
            "The list, and what's playing",
        )
        .build();
    let help = Menu::builder()
        .append_item(OPEN_LOGS, "Open the &log folder", "")
        .append_item(ABOUT, "&About Monsun", "")
        .build();
    MenuBar::builder()
        .append(file, "&File")
        .append(item, "&Item")
        .append(playback, "&Playback")
        .append(queue, "&Queue")
        .append(players, "P&layers")
        .append(view, "&View")
        .append(help, "&Help")
        .build()
}
