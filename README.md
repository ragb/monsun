# Monsun

A native Windows and macOS app for [Music Assistant](https://www.music-assistant.io/), made to work well with
screen readers. It does three things:

- Makes this computer a Music Assistant player, through [Sendspin](https://github.com/Sendspin/spec).
- Controls that player and all the others your account can use: playback, volume, queue, groups,
  moving the music between players, sleep timer.
- Browses and searches your music: library, home page recommendations, favorites, playlists, and
  whatever the server's music providers offer.

It is written in Rust with [wxDragon](https://github.com/AllenDang/wxDragon), so its controls are
the system's own. It is made and tested against Music Assistant 2.11.3.

Monsun is the monsoon, from the Portuguese *monção*: the wind sailors waited for to carry them across
the ocean. This one carries your music around the house.

## Installing

### Windows

Run `monsun-<version>-setup.exe`. It installs for your user only, needs no administrator rights,
and asks whether to start Monsun when you sign in to Windows. Installing a newer version closes a
running Monsun first and keeps your settings.

### macOS

Open `monsun-<version>-macos-<arch>.dmg` and drag Monsun to Applications. It runs on macOS 11 or later.
A build that isn't signed with a Developer ID needs, the first time, right-click > Open, or Open
Anyway in System Settings > Privacy & Security. macOS asks once to let it use the local network,
which it needs to find and reach the server. To uninstall, quit it and move it to the Bin; turn off
starting at log in first, in the preferences.

### First start

At the first start, Monsun looks for servers on your network; you can also type an address. Sign in
with Home Assistant (in your browser), with a Music Assistant user name and password, or with an
access token made in Music Assistant. The sign-in is kept in Windows' Credential Manager, or the
macOS keychain. Monsun uses
one account at a time: to change it, File > Sign out, and sign in again.

## Using it

The window has one list and, under it, a button that says what's playing. The list starts with
everything there is to open: Discover, Search, Artists, Albums and so on, with the queue and the
players at the end. `Enter` goes in and `Backspace` goes back. The search field is only there while
you search.

`Ctrl+Shift+S` sorts the open list: the library by name, artist, year, length, or what was added or
played last, whichever make sense for it. Each kind of list remembers its order. Albums and playlists
go back to their own order when you open them again; until then, playing from them follows the order
you see. Search results, recommendations and the like stay as the server ranks them.

The Filter field above a list, `Shift+Tab` from it or `Ctrl+Shift+F`, keeps only the rows with the text
you type. `Enter` goes to the list, and `Escape` brings all the rows back. It works in the library, inside artists, albums,
playlists and podcasts, and in a music provider's folders.

Typing the start of a name goes to it. Long lists of artists, albums and tracks are read as you go,
and a letter goes to the right place in them even when that part wasn't read yet.

In your playlists, `Alt+Up` and `Alt+Down` move a track, as in the queue. `Delete` on a playlist
deletes it, or takes it out of the library if a music service has it, and the ones made in Music
Assistant can be renamed from the context menu.

Podcast episodes and audiobooks can be marked as played or unplayed in the Item menu, View > Hide
played episodes leaves out the ones you heard, and Playback > Speed plays them faster or slower.

Playback > Add what's playing to favorites does it without looking for the track. On the radio it adds
the song that is on, when the station says which, and tells you the one it found.

The button, or `Ctrl+4`, opens the player's controls: position, volume, mute, shuffle and repeat.
`Escape` closes them. The status bar shows the connection and what this computer's player is doing.

Every command is in the menus with its key, and items have a context menu. On macOS, `Ctrl` in the
keys here is `Command`, `Alt` is `Option`, and the menu bar takes the place of the notification area.
The most used:

| Key | Does |
| --- | --- |
| `Enter` | Opens an artist, album, playlist or folder; plays a track |
| `Backspace` | Goes back to the list before |
| `Alt+Home` | Goes to the start list |
| `Ctrl+2`, `Ctrl+3`, `Ctrl+1` | The queue, the players, and back to the music |
| `F6` | Moves between the list and what's playing |
| `Ctrl+Enter` | Plays the item |
| `Shift+Enter` | Adds it to the queue |
| `Ctrl+Shift+Enter` | Plays it next |
| `Ctrl+F` | Searches |
| `Ctrl+Shift+S` | Sorts the list |
| `Ctrl+Shift+F` | Filters the list |
| `F7`, `F8`, `F9` | Previous track, play or pause, next track |
| `Ctrl+Up`, `Ctrl+Down`, `Ctrl+M` | Volume and mute |
| `Ctrl+T` | Says what's playing |
| `Ctrl+Shift+D` | Adds what's playing to the favorites |
| `Ctrl+P` | Controls the next player |
| `Ctrl+J` | Joins another player, to play the same together |
| `Ctrl+G` | Chooses which players are in the group |

Closing the window hides it in the notification area, and the music goes on. The player lives inside
the app: File > Exit (`Ctrl+Q`) stops it and takes it off the server.

### Players

`Ctrl+3` lists the players. `Enter` chooses the one that play, volume and the rest go to. The Players
menu and the context menu are about the row you are on or, outside that list, the player you control:

- **Join another player** plays along with it. **Leave** goes back to playing alone, and the others go on.
- **Players in the group** ticks all who play together, whichever of them you start from.
- **Move the music to another player** goes on playing there, and **Bring the music here** is the reverse.

### Global hotkeys

These work in every program, on this computer's player. They are off until you turn them on, at the
first start or in the preferences:

| Key | Does |
| --- | --- |
| `Ctrl+Alt+Shift+Space` | Play or pause |
| `Ctrl+Alt+Shift+End` | Stop |
| `Ctrl+Alt+Shift+Page Up`, `Page Down` | Previous, next track |
| `Ctrl+Alt+Shift+Up`, `Down`, `M` | Volume and mute |
| `Ctrl+Alt+Shift+W` | Says what's playing |
| `Ctrl+Alt+Shift+S` | Shows or hides the window |

The preferences change them. Adding what's playing to the favorites has no hotkey until you give it
one. There is also a second set, empty at first, for the player selected in
the app.

### Preferences

`Ctrl+,` opens them:

- **General**: start with Windows (hidden in the notification area), keep running there when the
  window is closed, say new tracks, and how far the volume and skip keys go.
- **Item details**: what is said of each song, album and so on after its name, such as the artist, the length, the source
  it comes from or its sound quality. `Space` shows or hides one, and `Alt+Up` and `Alt+Down` put
  them in order.
- **This computer**: whether it's a player, its name, its sound output, and a delay to make up for.
- **Global hotkeys**: turn them on or off, and change them.

## Files

- Settings: `%APPDATA%\Monsun\config`; on macOS `~/Library/Application Support/Monsun`
- Logs: `%LOCALAPPDATA%\Monsun\data`; on macOS `~/Library/Application Support/Monsun/logs`
  (Help > Open the log folder)

For a second copy with its own settings, set `MONSUN_CONFIG_DIR` to a folder.
`MONSUN_SILENT=1` runs the player without opening a sound device.

`monsun --tray` starts hidden in the notification area, which is what starting with Windows does.
`monsun --exit` closes the running copy, and `monsun --help` lists the options.

## Building

On Windows, needs Rust, Visual Studio 2022 with the C++ tools and CMake, and
[NSIS](https://nsis.sourceforge.io/) for the installer.

```
cargo build --release
powershell -ExecutionPolicy Bypass -File installer\package.ps1
```

On macOS, needs Rust, Xcode (or its command line tools) and CMake.

```
cargo build --release
installer/package-macos.sh
```

The app is signed with the first Developer ID Application, or else Apple Development, identity in
your keychain, so that macOS takes each new build for the same app and doesn't ask again to let it
read the saved sign-in. Without one it is signed ad hoc. `installer/package-macos.sh --help` tells
how to choose the identity and how to make one app for both Intel and Apple silicon. The installer or disk image goes to `dist`. `cargo test` runs the unit tests; `tests/server.rs` also runs
against a real server when `MONSUN_TEST_SERVER`, `MONSUN_TEST_USER` and `MONSUN_TEST_PASSWORD`
are set. Use a throwaway one: the test plays its music.
