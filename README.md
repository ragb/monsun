# Monsun

A native Windows app for [Music Assistant](https://www.music-assistant.io/), made to work well with
screen readers. It does three things:

- Makes this computer a Music Assistant player, through [Sendspin](https://github.com/Sendspin/spec).
- Controls that player and all the others your account can use: playback, volume, queue, groups,
  moving the music between players, sleep timer.
- Browses and searches your music: library, home page recommendations, favorites, playlists, and
  whatever the server's music providers offer.

It is written in Rust with [wxDragon](https://github.com/AllenDang/wxDragon), so its controls are
Windows' own. It is made and tested against Music Assistant 2.11.3.

Monsun is the monsoon, from the Portuguese *monção*: the wind sailors waited for to carry them across
the ocean. This one carries your music around the house.

## Installing

Run `monsun-<version>-setup.exe`. It installs for your user only, needs no administrator rights,
and asks whether to start Monsun when you sign in to Windows. Installing a newer version closes a
running Monsun first and keeps your settings.

At the first start, Monsun looks for servers on your network; you can also type an address. Sign in
with Home Assistant (in your browser), with a Music Assistant user name and password, or with an
access token made in Music Assistant. The sign-in is kept in Windows' Credential Manager. Monsun uses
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

The button, or `Ctrl+4`, opens the player's controls: position, volume, mute, shuffle and repeat.
`Escape` closes them. The status bar shows the connection and what this computer's player is doing.

Every command is in the menus with its key, and items have a context menu. The most used:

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
| `F7`, `F8`, `F9` | Previous track, play or pause, next track |
| `Ctrl+Up`, `Ctrl+Down`, `Ctrl+M` | Volume and mute |
| `Ctrl+T` | Says what's playing |
| `Ctrl+P` | Controls the next player |

Closing the window hides it in the notification area, and the music goes on. The player lives inside
the app: File > Exit (`Ctrl+Q`) stops it and takes it off the server.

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

The preferences change them. There is also a second set, empty at first, for the player selected in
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

- Settings: `%APPDATA%\Monsun\config`
- Logs: `%LOCALAPPDATA%\Monsun\data` (Help > Open the log folder)

For a second copy with its own settings, set `MONSUN_CONFIG_DIR` to a folder.
`MONSUN_SILENT=1` runs the player without opening a sound device.

`monsun --tray` starts hidden in the notification area, which is what starting with Windows does.
`monsun --exit` closes the running copy, and `monsun --help` lists the options.

## Building

Needs Rust, Visual Studio 2022 with the C++ tools and CMake, and [NSIS](https://nsis.sourceforge.io/)
for the installer.

```
cargo build --release
powershell -ExecutionPolicy Bypass -File installer\package.ps1
```

The installer goes to `dist\`. `cargo test` runs the unit tests; `tests/server.rs` also runs
against a real server when `MONSUN_TEST_SERVER`, `MONSUN_TEST_USER` and `MONSUN_TEST_PASSWORD`
are set. Use a throwaway one: the test plays its music.
