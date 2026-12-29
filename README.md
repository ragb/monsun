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
access token made in Music Assistant. The sign-in is kept in Windows' Credential Manager.

## Using it

The window has three pages, Music (`Ctrl+1`), Queue (`Ctrl+2`) and Players (`Ctrl+3`), above
the controls of the player you're controlling. `F6` moves between the areas. Every command is in the
menus with its key, and items have a context menu. The most used:

| Key | Does |
| --- | --- |
| `Enter` | Opens an artist, album, playlist or folder; plays a track |
| `Backspace` | Goes back to the list before |
| `Ctrl+Enter` | Plays the item |
| `Shift+Enter` | Adds it to the queue |
| `Ctrl+Shift+Enter` | Plays it next |
| `Ctrl+F` | Searches |
| `F7`, `F8`, `F9` | Previous track, play or pause, next track |
| `Ctrl+Up`, `Ctrl+Down`, `Ctrl+M` | Volume and mute |
| `Ctrl+T` | Says what's playing |
| `Ctrl+P` | Controls the next player |

Closing the window hides it in the notification area, and the music goes on. The player lives inside
the app: File > Exit (`Ctrl+Q`) stops it and takes it off the server.

### Global hotkeys

These work in every program, on this computer's player:

| Key | Does |
| --- | --- |
| `Ctrl+Alt+Shift+Space` | Play or pause |
| `Ctrl+Alt+Shift+End` | Stop |
| `Ctrl+Alt+Shift+Page Up`, `Page Down` | Previous, next track |
| `Ctrl+Alt+Shift+Up`, `Down`, `M` | Volume and mute |
| `Ctrl+Alt+Shift+W` | Says what's playing |
| `Ctrl+Alt+Shift+S` | Shows or hides the window |

File > Global hotkeys changes them. It also has a second set, empty at first, for the player
selected in the app.

## Files

- Settings: `%APPDATA%\Monsun\config`
- Logs: `%LOCALAPPDATA%\Monsun\data` (Help > Open the log folder)

For a second copy with its own settings, set `MONSUN_CONFIG_DIR` to a folder.
`MONSUN_SILENT=1` runs the player without opening a sound device.

`monsun --tray` starts hidden, `monsun --exit` closes the running copy.

## Building

Needs Rust, Visual Studio 2022 with the C++ tools and CMake, and [NSIS](https://nsis.sourceforge.io/)
for the installer.

```
cargo build --release
powershell -File installer\package.ps1
```

The installer goes to `dist\`. `cargo test` runs the unit tests; `tests/server.rs` also runs
against a real server when `MONSUN_TEST_SERVER`, `MONSUN_TEST_USER` and `MONSUN_TEST_PASSWORD`
are set. Use a throwaway one: the test plays its music.
