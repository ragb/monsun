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
    CROSSFADE, CROSSFADE_SETTINGS, PREVIOUS_PANE, RECONNECT,
);

/// The first of the players in the player bar's menu, and how many it has at most.
pub const PLAYER_FIRST: Id = 6600;
pub const PLAYERS_LISTED: usize = 50;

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
        None => (SIGN_IN, SIGN_OUT, tr!("Sign &in…").to_owned()),
        Some("") => (SIGN_OUT, SIGN_IN, tr!("Sign &out…").to_owned()),
        Some(user) => (
            SIGN_OUT,
            SIGN_IN,
            tr!("Sign &out {user}…", user = user.replace('&', "&&")),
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
                tr!("Your Music Assistant account"),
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
            Some((name, false)) => tr!("&Control {name}", name = name.replace('&', "&&")),
            Some((name, true)) => tr!("&Controlling {name}", name = name.replace('&', "&&")),
            None => tr!("&Control this player").into(),
        }
    }

    pub fn leave(&self) -> String {
        match &self.joined_to {
            Some(leader) => tr!("&Leave {leader}", leader = leader.replace('&', "&&")),
            None => tr!("&Leave the group").into(),
        }
    }

    pub fn power(&self) -> &'static str {
        match self.on {
            Some(true) => tr!("Turn &off"),
            Some(false) => tr!("Turn &on"),
            None => tr!("Turn &on or off"),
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
            tr!("&Move the music to another player…"),
            self.can_move,
        );
        set(BRING, tr!("&Bring the music here…"), self.can_bring);
        set(POWER, self.power(), self.on.is_some());
    }
}

pub fn menu_bar() -> MenuBar {
    let file = Menu::builder()
        .append_item(
            SETTINGS,
            &menu!("&Preferences…\tCtrl+,"),
            tr!("The player on this computer, hotkeys and more"),
        )
        .append_separator()
        .append_item(
            HIDE,
            &if cfg!(windows) {
                menu!("Hide to the &notification area\tCtrl+W")
            } else {
                menu!("Hide to the &menu bar\tCtrl+W")
            },
            tr!("Close the window and keep playing"),
        )
        .append_item(
            EXIT,
            &menu!("E&xit\tCtrl+Q"),
            tr!("Stop the player on this computer and quit"),
        )
        .build();
    let item = Menu::builder()
        .append_item(PLAY, &menu!("&Play\tCtrl+Enter"), tr!("Play it now"))
        .append_item(
            PLAY_NEXT,
            &menu!("Play &next\tCtrl+Shift+Enter"),
            tr!("Play it after the current track"),
        )
        .append_item(
            ADD_TO_QUEUE,
            &menu!("Add to the &queue\tShift+Enter"),
            tr!("Play it after everything else"),
        )
        .append_item(
            START_RADIO,
            tr!("Start a &radio from it"),
            tr!("Play music like it"),
        )
        .append_separator()
        .append_item(
            FAVORITE,
            &menu!("Add to or remove from &favorites\tCtrl+D"),
            "",
        )
        .append_item(IN_LIBRARY, tr!("Add to or remove from the &library"), "")
        .append_item(ADD_TO_PLAYLIST, &menu!("Add to a play&list…\tCtrl+L"), "")
        .append_item(
            MARK_PLAYED,
            tr!("Mark as pla&yed or unplayed"),
            tr!("For podcast episodes and audiobooks"),
        )
        .append_separator()
        .append_item(GO_TO_ARTIST, tr!("Go to the &artist"), "")
        .append_item(GO_TO_ALBUM, tr!("Go to the al&bum"), "")
        .build();
    let playback = Menu::builder()
        .append_item(PLAY_PAUSE, &menu!("&Play or pause\tF8"), "")
        .append_item(STOP, &menu!("&Stop\tShift+F8"), "")
        .append_item(PREVIOUS, &menu!("P&revious track\tF7"), "")
        .append_item(NEXT, &menu!("&Next track\tF9"), "")
        .append_item(REWIND, &menu!("Skip &back\tShift+F7"), "")
        .append_item(FORWARD, &menu!("Skip &forward\tShift+F9"), "")
        .append_item(SPEED, tr!("Spee&d…"), tr!("For podcasts and audiobooks"))
        .append_separator()
        .append_item(VOLUME_UP, &menu!("Volume &up\tCtrl+Up"), "")
        .append_item(VOLUME_DOWN, &menu!("Volume &down\tCtrl+Down"), "")
        .append_item(MUTE, &menu!("&Mute or unmute\tCtrl+M"), "")
        .append_separator()
        .append_item(WHATS_PLAYING, &menu!("Say &what's playing\tCtrl+T"), "")
        .append_item(
            FAVORITE_PLAYING,
            &menu!("Add what's playing to fa&vorites\tCtrl+Shift+D"),
            tr!("On the radio, the song that is on"),
        )
        .build();
    let queue = Menu::builder()
        .append_check_item(
            SHUFFLE,
            &menu!("&Shuffle\tCtrl+H"),
            tr!("Play the queue in random order"),
        )
        .append_radio_item(REPEAT_OFF, tr!("Repeat &off"), "")
        .append_radio_item(REPEAT_ONE, tr!("Repeat this &track"), "")
        .append_radio_item(REPEAT_ALL, tr!("Repeat the whole &queue"), "")
        .append_check_item(AUTOPLAY, tr!("&Keep playing similar music at the end"), "")
        .append_check_item(
            CROSSFADE,
            tr!("Cross&fade"),
            tr!("Fade each track into the next. Not every player can"),
        )
        .append_item(
            CROSSFADE_SETTINGS,
            tr!("Crossf&ade settings…"),
            tr!("How tracks fade, and for how long"),
        )
        .append_separator()
        .append_item(
            QUEUE_REMOVE,
            tr!("&Remove the selected track"),
            tr!("Delete in the queue"),
        )
        .append_item(
            QUEUE_UP,
            tr!("Move the selected track &up"),
            tr!("Alt+Up in the queue"),
        )
        .append_item(
            QUEUE_DOWN,
            tr!("Move the selected track &down"),
            tr!("Alt+Down in the queue"),
        )
        .append_separator()
        .append_item(QUEUE_SAVE, tr!("Save as a &playlist…"), "")
        .append_item(QUEUE_CLEAR, tr!("&Clear the queue"), "")
        .build();
    let players = Menu::builder()
        .append_item(
            SELECT_PLAYER,
            tr!("&Control this player"),
            tr!("Send play, volume and the rest to it"),
        )
        .append_item(NEXT_PLAYER, &menu!("Control the &next player\tCtrl+P"), "")
        .append_separator()
        .append_item(
            JOIN,
            &menu!("&Join another player…\tCtrl+J"),
            tr!("Play the same as another player, together with it"),
        )
        .append_item(
            UNGROUP,
            tr!("&Leave the group"),
            tr!("Stop playing together. The others go on"),
        )
        .append_item(
            GROUP,
            &menu!("&Players in the group…\tCtrl+G"),
            tr!("Choose which players play together"),
        )
        .append_separator()
        .append_item(
            TRANSFER,
            tr!("&Move the music to another player…"),
            tr!("Go on playing somewhere else"),
        )
        .append_item(
            BRING,
            tr!("&Bring the music here…"),
            tr!("Go on playing here what another player plays"),
        )
        .append_separator()
        .append_item(
            SLEEP_TIMER,
            tr!("&Sleep timer…"),
            tr!("Stop after some time"),
        )
        .append_item(POWER, tr!("Turn &on or off"), "")
        .build();
    let view = Menu::builder()
        .append_item(
            HOME,
            &menu!("S&tart\tAlt+Home"),
            tr!("Music to go on with, your library, and recommendations"),
        )
        .append_item(PAGE_MUSIC, &menu!("&Music\tCtrl+1"), "")
        .append_item(PAGE_QUEUE, &menu!("&Queue\tCtrl+2"), "")
        .append_item(PAGE_PLAYERS, &menu!("&Players\tCtrl+3"), "")
        .append_item(
            PLAYER_WINDOW,
            &menu!("Player &controls…\tCtrl+4"),
            tr!("Position, volume, shuffle, repeat and crossfade"),
        )
        .append_separator()
        .append_item(SEARCH, &menu!("&Search\tCtrl+F"), "")
        .append_item(
            BACK,
            &menu!("&Back\tAlt+Left"),
            tr!("Back to where you were. Backspace in the list"),
        )
        .append_item(
            FILTER,
            &menu!("&Filter the list…\tCtrl+Shift+F"),
            tr!("Show only the rows with some text"),
        )
        .append_item(
            SORT,
            &menu!("S&ort by…\tCtrl+Shift+S"),
            tr!("The order of the list"),
        )
        .append_check_item(
            HIDE_PLAYED,
            tr!("&Hide played episodes"),
            tr!("In podcasts"),
        )
        .append_item(REFRESH, &menu!("&Refresh\tF5"), "")
        .append_item(
            NEXT_PANE,
            &menu!("Move to the next &area\tF6"),
            tr!("The toolbar, the sidebar, the page and the player"),
        )
        .append_item(
            PREVIOUS_PANE,
            &menu!("Move to the pre&vious area\tShift+F6"),
            "",
        )
        .build();
    let help = Menu::builder()
        .append_item(OPEN_LOGS, tr!("Open the &log folder"), "")
        .append_item(ABOUT, tr!("&About Monsun"), "")
        .build();
    MenuBar::builder()
        .append(file, tr!("&File"))
        .append(item, tr!("&Item"))
        .append(playback, tr!("&Playback"))
        .append(queue, tr!("&Queue"))
        .append(players, tr!("P&layers"))
        .append(view, tr!("&View"))
        .append(help, tr!("&Help"))
        .build()
}
