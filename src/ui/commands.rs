//! Every command, and the menu bar that lists them all with their keys.

use wxdragon::prelude::*;

wx_utils::seq_ids!(6100 =>
    SIGN_IN, SIGN_OUT, SETTINGS, _HOTKEYS, HIDE, EXIT, SHOW,
    OPEN, PLAY, _PLAY_FROM_HERE, _PLAY_REPLACE, PLAY_NEXT, ADD_TO_QUEUE, START_RADIO,
    FAVORITE, IN_LIBRARY, ADD_TO_PLAYLIST, REMOVE_FROM_PLAYLIST, GO_TO_ARTIST, GO_TO_ALBUM, SIMILAR,
    SEARCH, BACK, REFRESH,
    QUEUE_REMOVE, QUEUE_UP, QUEUE_DOWN, QUEUE_CLEAR, QUEUE_SAVE, SHUFFLE, REPEAT_OFF, REPEAT_ONE, REPEAT_ALL, AUTOPLAY,
    PLAY_PAUSE, STOP, PREVIOUS, NEXT, REWIND, FORWARD, VOLUME_UP, VOLUME_DOWN, MUTE, WHATS_PLAYING,
    SELECT_PLAYER, NEXT_PLAYER, GROUP, UNGROUP, TRANSFER, POWER, SLEEP_TIMER, _PLAY_HERE,
    PAGE_MUSIC, PAGE_QUEUE, PAGE_PLAYERS, NEXT_PANE,
    OPEN_LOGS, ABOUT, HOME, PLAYER_WINDOW, SORT,
);

/// Puts "Sign in" at the top of the File menu or, when `user` is signed in, "Sign out".
pub fn show_account(menu_bar: &MenuBar, user: Option<&str>) {
    let Some(file) = menu_bar.get_menu(0) else { return };
    let (id, other, label) = match user {
        None => (SIGN_IN, SIGN_OUT, "Sign &in…".to_owned()),
        Some("") => (SIGN_OUT, SIGN_IN, "Sign &out…".to_owned()),
        Some(user) => (SIGN_OUT, SIGN_IN, format!("Sign &out {}…", user.replace('&', "&&"))),
    };
    if menu_bar.find_item(other).is_some() {
        file.delete(other);
    }
    match menu_bar.find_item(id) {
        Some(item) if item.get_label() != label => item.set_label(&label),
        Some(_) => {}
        None => {
            file.insert(0, id, &label, "Your Music Assistant account", ItemKind::Normal);
        }
    }
}

pub fn menu_bar() -> MenuBar {
    let file = Menu::builder()
        .append_item(SETTINGS, "&Preferences…\tCtrl+,", "The player on this computer, hotkeys and more")
        .append_separator()
        .append_item(HIDE, "Hide to the &notification area\tCtrl+W", "Close the window and keep playing")
        .append_item(EXIT, "E&xit\tCtrl+Q", "Stop the player on this computer and quit")
        .build();
    let item = Menu::builder()
        .append_item(PLAY, "&Play\tCtrl+Enter", "Play it now")
        .append_item(PLAY_NEXT, "Play &next\tCtrl+Shift+Enter", "Play it after the current track")
        .append_item(ADD_TO_QUEUE, "Add to the &queue\tShift+Enter", "Play it after everything else")
        .append_item(START_RADIO, "Start a &radio from it", "Play music like it")
        .append_separator()
        .append_item(FAVORITE, "Add to or remove from &favorites\tCtrl+D", "")
        .append_item(IN_LIBRARY, "Add to or remove from the &library", "")
        .append_item(ADD_TO_PLAYLIST, "Add to a play&list…\tCtrl+L", "")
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
        .append_separator()
        .append_item(VOLUME_UP, "Volume &up\tCtrl+Up", "")
        .append_item(VOLUME_DOWN, "Volume &down\tCtrl+Down", "")
        .append_item(MUTE, "&Mute or unmute\tCtrl+M", "")
        .append_separator()
        .append_item(WHATS_PLAYING, "Say &what's playing\tCtrl+T", "")
        .build();
    let queue = Menu::builder()
        .append_check_item(SHUFFLE, "&Shuffle\tCtrl+H", "Play the queue in random order")
        .append_radio_item(REPEAT_OFF, "Repeat &off", "")
        .append_radio_item(REPEAT_ONE, "Repeat this &track", "")
        .append_radio_item(REPEAT_ALL, "Repeat the whole &queue", "")
        .append_check_item(AUTOPLAY, "&Keep playing similar music at the end", "")
        .append_separator()
        .append_item(QUEUE_REMOVE, "&Remove the selected track", "Delete in the queue")
        .append_item(QUEUE_UP, "Move the selected track &up", "Alt+Up in the queue")
        .append_item(QUEUE_DOWN, "Move the selected track &down", "Alt+Down in the queue")
        .append_separator()
        .append_item(QUEUE_SAVE, "Save as a &playlist…", "")
        .append_item(QUEUE_CLEAR, "&Clear the queue", "")
        .build();
    let players = Menu::builder()
        .append_item(SELECT_PLAYER, "&Control this player", "Send play, volume and the rest to it")
        .append_item(NEXT_PLAYER, "Control the &next player\tCtrl+P", "")
        .append_separator()
        .append_item(GROUP, "&Group with other players…\tCtrl+G", "Play the same on several players")
        .append_item(UNGROUP, "&Leave the group", "")
        .append_item(TRANSFER, "&Move the music to another player…", "Go on playing somewhere else")
        .append_item(SLEEP_TIMER, "&Sleep timer…", "Stop after some time")
        .append_item(POWER, "Turn &on or off", "")
        .build();
    let view = Menu::builder()
        .append_item(HOME, "S&tart\tAlt+Home", "The list that leads to all the others")
        .append_item(PAGE_MUSIC, "&Music\tCtrl+1", "")
        .append_item(PAGE_QUEUE, "&Queue\tCtrl+2", "")
        .append_item(PAGE_PLAYERS, "&Players\tCtrl+3", "")
        .append_item(PLAYER_WINDOW, "Player &controls…\tCtrl+4", "Position, volume, shuffle and repeat")
        .append_separator()
        .append_item(SEARCH, "&Search\tCtrl+F", "")
        .append_item(BACK, "&Back\tAlt+Left", "Back to where you were. Backspace in the list")
        .append_item(SORT, "S&ort by…\tCtrl+Shift+S", "The order of the list")
        .append_item(REFRESH, "&Refresh\tF5", "")
        .append_item(NEXT_PANE, "Move to the next &area\tF6", "The list, and what's playing")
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
