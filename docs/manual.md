# Monsun manual

English | [Português (Portugal)](manual.pt-PT.md) | [Português (Brasil)](manual.pt-BR.md)

Monsun plays and controls the music of your [Music Assistant](https://www.music-assistant.io/) server
from Windows or macOS. It is made to be used with the keyboard and a screen reader.

Contents:

- [Installing](#installing)
- [First start](#first-start)
- [The window](#the-window)
- [Finding music](#finding-music)
- [Playing music](#playing-music)
- [The queue](#the-queue)
- [Players](#players)
- [Favorites, library and playlists](#favorites-library-and-playlists)
- [Podcasts and audiobooks](#podcasts-and-audiobooks)
- [Global hotkeys](#global-hotkeys)
- [Preferences](#preferences)
- [When something is wrong](#when-something-is-wrong)
- [All the keys](#all-the-keys)

The keys here are the Windows ones. On macOS, use `Command` for `Ctrl` and `Option` for `Alt`. Where this
manual says notification area, macOS has the menu bar.

## Installing

You need a Music Assistant server. Monsun is tested with version 2.11.3.

### Windows

1. Download `monsun-<version>-setup.exe` from the [latest release](https://github.com/ragb/monsun/releases/latest) and run
   it. It doesn't need administrator rights. If Windows says it protected your PC, choose More info, then
   Run anyway.
2. Choose the folder, whether you want a desktop shortcut, and whether Monsun starts when you log in.
3. On the last page, leave "Start Monsun now" checked.

To update, run the newer installer. It closes Monsun first and keeps your settings.

To uninstall, use Windows' list of installed apps. It asks whether to remove your settings and saved
sign-in too.

### macOS

1. Download `monsun-<version>-macos-universal.dmg` from the [latest release](https://github.com/ragb/monsun/releases/latest),
   open it and drag Monsun to Applications. It needs macOS 11 or later.
2. The first time, macOS refuses to open it. Close the message, then choose Open Anyway in System Settings >
   Privacy & Security.
3. When macOS asks, allow Monsun to use the local network. It needs that to reach your server.

To uninstall, first turn off starting at log in, in the preferences. Then quit Monsun and move it to
the Bin.

## First start

1. **Choose the server.** Monsun lists the ones it finds on your network. You can also type an address,
   such as `http://192.168.1.10:8095`.
2. **Sign in**, in one of the ways your server offers:
   - with Home Assistant, in your browser
   - with a Music Assistant user name and password
   - with an access token, made in your profile's settings in Music Assistant
3. **Answer a few questions:** whether this computer is a player, its name and sound output, whether
   Monsun starts with the computer, whether it keeps running when you close the window, and whether to
   use global hotkeys. You can change all of them later in the [preferences](#preferences).

You stay signed in. Monsun uses one account at a time: to change it, choose File > Sign out, and sign
in again.

## The window

Under the menu bar, which has every command and its key, the window has four areas:

- **The toolbar:** Back, Refresh, Sort, Filter, Queue and Players.
- **The sidebar**, on the left: the search field, and a tree with the start screen, recommendations, everything in
  your library, your playlists and the folders of your music providers.
- **The page:** what you chose in the sidebar, or opened from there.
- **The player**, at the foot: what's playing and its cover, Previous, Play, Next, Shuffle, Repeat, the position, the
  volume, and which player you control.

`F6` goes to the next area, and `Shift+F6` to the previous one. On macOS they pass over the toolbar.

A group of buttons is one stop for `Tab`. The arrows move inside it.

Below it all is the status bar, with the connection or the last message, and what this computer's player is
doing. If the connection is lost, a message above the page says why, with a button to try again at once.
When something else doesn't work, a message shows there for ten seconds, and stays in the status bar after that.

### The sidebar

The arrows move through the tree, and the page follows. `Enter` or `Tab` goes to the page. The right arrow on
Playlists shows each of them.

### The start screen

Monsun opens here. It shows covers in rows, each with a heading: the podcasts and audiobooks you haven't
finished, what you played last, and recommendations from your server and music services.

- The arrows move between covers, in every direction.
- `Home` and `End` go to the start and end of a row, and `Ctrl+Home` and `Ctrl+End` to the first and last cover.
- Type the start of a name to go to it.
- Show all, where a row ends with it, opens everything it has.

### Covers and tables

Artists, albums, playlists, radio stations, podcasts and audiobooks are covers. Tracks, episodes, the queue and the
players are tables, with a column for each detail. On Windows, tables have small covers in their rows. Only what has a
picture on the server shows one, and a list where nothing does is a table. The arrows move through both, and typing
the start of a name goes to it.

Favorites, recommendations, a search of everything and genres look like the start screen, with a row for each kind.

### Artists, albums, playlists and podcasts

Each has a page with its picture, and buttons to play it, shuffle it, make it a favorite and more. What's in it comes
below, and `Tab` goes there.

An artist's page has four tabs: Albums, Top tracks, All tracks and Similar artists. Press `Tab` to get to them, and the
left and right arrows to change.

### Opening things

- `Enter` opens what you're on, or plays it if it's a track, a radio station or an episode.
- `Backspace` goes back.
- `Alt+Home` goes back to the start screen from anywhere.
- The context menu key, or `Shift+F10`, has everything you can do with the item.

### Closing the window

Closing the window doesn't stop the music: Monsun goes on in the notification area. To quit, choose
File > Exit, or press `Ctrl+Q`. This computer then stops being a player.

## Finding music

### Search

Press `Ctrl+F` anywhere, or use the search field in the sidebar. Type, and press `Enter`. The Kind field below it limits the search
to artists, albums, tracks and so on.

### Jump to a name

In any list, type the start of a name to go to it.

### Filter

Above most lists there is a Filter field. Press `Shift+Tab` from the list, or `Ctrl+Shift+F`, and type:
only the rows with that text stay.

- `Enter` goes to the list.
- `Escape` brings all the rows back.

You can filter the library, what's inside artists, playlists and podcasts, and the folders of a
music provider.

### Sort

`Ctrl+Shift+S` asks for the order. The choices depend on the list, such as name, artist, album, newest,
recently added, most played or longest.

Each kind of library list remembers its order. Albums and playlists go back to their own order the next
time you open them. Until then, playing from one follows the order you see. Search results and
recommendations can't be sorted.

## Playing music

On a track, `Enter` plays it. On an artist, album or playlist, `Enter` opens it and `Ctrl+Enter` plays it.

| Key | Does |
| --- | --- |
| `Ctrl+Enter` | Plays the item now |
| `Ctrl+Shift+Enter` | Plays it after the current track |
| `Shift+Enter` | Adds it to the end of the queue |

Item > Start a radio from it plays music like it.

While something plays:

| Key | Does |
| --- | --- |
| `F8` | Play or pause |
| `Shift+F8` | Stop |
| `F7`, `F9` | Previous track, next track |
| `Shift+F7`, `Shift+F9` | Skip back, skip forward |
| `Ctrl+Up`, `Ctrl+Down` | Volume |
| `Ctrl+M` | Mute or unmute |
| `Ctrl+T` | Says what's playing |

`Ctrl+4`, or the button at the foot of the window that says what's playing, opens the player's controls: player, position, volume, mute,
shuffle, repeat, crossfade, and a button to add what's playing to the favorites. `Escape` closes them.

The music goes to the player you control, which may not be this computer. See [Players](#players).

### Media keys

The media keys on your keyboard, the buttons on your headset and the system's own media controls work
too, with nothing to set up. On Windows, those are in quick settings and on the lock screen. On macOS, they
are in Control Center, under Now Playing. They show what's playing, and can move to another position.

They are for this computer's player, whichever one you control in the window, and only while it's playing or
paused. When it stops, the keys go back to your other programs.

## The queue

`Ctrl+2`, or the Queue button, shows what's going to play.

- `Enter` plays from that track.
- `Delete` removes it.
- `Alt+Up` and `Alt+Down` move it.
- `Backspace` goes back to your music.

Two buttons above it save the queue as a playlist and clear it. `Shift+Tab` goes to them.

The Queue menu also has shuffle (`Ctrl+H`), repeat, going on with similar music at the end, saving the
queue as a playlist, and clearing it.

**Crossfade**, in the same menu, fades each track into the next. It's for the player you control, and dimmed if that
player can't do it. **Crossfade settings** has how it fades:

- **Standard** lowers one track as the next comes in, for as long as you choose. That length is the same for every
  player, and only there if your account can change the server's settings.
- **Smart** follows the beat of the music. It's only there if your server can do it.

Changing how a player fades stops its music for a moment.

## Players

`Ctrl+3`, or the Players button, lists your players: this computer, and all the others your account can use. Each one says what
it's doing, its volume, and who it plays with.

### Choose which one you control

Press `Enter` on a player. From then on, everything you play and every playback key goes to it. `Ctrl+P`
goes to the next player from anywhere.

In the list of players, `Space`, the volume keys and the Players menu are about the player you're on, even
if you control another. Everywhere else, they're about the one you control. The first item of the Players
menu says which player that is.

### Play together on several players

- **To join another player**, press `Ctrl+J` and choose which. The ones that are playing come first.
- **To choose who plays together**, press `Ctrl+G` and check the players you want. It works from any
  player of the group.
- **To play alone again**, choose Players > Leave. The others go on playing.

A player only offers the ones it can play together with.

### Move the music

- **Move the music to another player** goes on playing somewhere else, from the same place in the queue.
- **Bring the music here** does the reverse: it gets the music of another player.

### Sleep timer and power

Players > Sleep timer stops the music after some minutes. Type 0 to cancel it. Players that can be turned
on and off have that in the same menu.

## Favorites, library and playlists

- `Ctrl+D` adds the item to your favorites, or removes it.
- `Ctrl+Shift+D` adds what's playing, wherever you are. On the radio, it adds the song that is on, if the
  station says which it is and your music services have it. Monsun tells you which song it added: it's
  found by name, so check that it's the right one.
- Item > Add to or remove from the library does what it says.
- `Ctrl+L` adds a track to a playlist, or to a new one.

In a playlist you can change:

- `Alt+Up` and `Alt+Down` move a track. This needs the playlist's own order and no filter.
- `Delete` removes it from the playlist.

In the list of playlists, `Delete` removes the one you're on, after asking. A playlist made in Music
Assistant is deleted for good. One from a music service only leaves your library. The ones made in Music
Assistant can also be renamed, from the context menu.

## Podcasts and audiobooks

- Item > Mark as played or unplayed keeps track of what you heard.
- View > Hide played episodes leaves only the ones you haven't heard.
- Playback > Speed plays from half to three times the normal speed.

## Global hotkeys

These control the music from any program. They are off until you turn them on, at the first start or in
the preferences. They are for this computer's player, whichever one you control in the window:

| Key | Does |
| --- | --- |
| `Ctrl+Alt+Shift+Space` | Play or pause |
| `Ctrl+Alt+Shift+End` | Stop |
| `Ctrl+Alt+Shift+Page Up` | Previous track |
| `Ctrl+Alt+Shift+Page Down` | Next track |
| `Ctrl+Alt+Shift+Up` | Volume up |
| `Ctrl+Alt+Shift+Down` | Volume down |
| `Ctrl+Alt+Shift+M` | Mute or unmute |
| `Ctrl+Alt+Shift+W` | Says what's playing |
| `Ctrl+Alt+Shift+S` | Shows or hides the window |

To change them, open Preferences > Global hotkeys > Change hotkeys. There you can also:

- give a key to adding what's playing to the favorites, which has none at first
- set keys for the player you control, on the "Selected player" tab

If another program already uses a key, Monsun tells you which.

## Preferences

`Ctrl+,` opens them. They have four tabs.

**General**

- the language of Monsun, which changes the next time you start it
- start with the computer, hidden in the notification area
- keep running there when the window is closed or minimized
- say each new track on the player you control
- show covers and photos. Without them, everything in lists is in tables. It changes the next time you start Monsun
- how much each press of the volume keys changes, and how far skipping goes

**Item details**

What you hear after the name of each song, album and so on: artist, album, year, length, source, sound
quality and others. `Space` shows or hides one, and `Alt+Up` and `Alt+Down` change their order.

**This computer**

- whether it's a player, its name, and its sound output
- a delay to make up for, in milliseconds. Raise it if this computer plays late next to other players, as
  Bluetooth speakers can

**Global hotkeys**

Turns them on or off, and changes them.

## When something is wrong

**The server isn't found.** Type its address, with the port, such as `http://192.168.1.10:8095`. On macOS,
check that Monsun is allowed in System Settings > Privacy & Security > Local Network.

**There's no sound.** Check which player you control: the foot of the window says it. If it's this
computer, check the sound output in the preferences. The status bar says what its player is doing.

**This computer isn't in the list of players.** Check that "Use this computer as a player" is on in the
preferences.

**A hotkey does nothing.** Check that global hotkeys are on in the preferences. If they are, another
program may have the same key: choose another one.

**The music isn't in time with another player.** Change the delay in Preferences > This computer.

**You want to report a problem.** Help > Open the log folder has the files that say what happened.

## All the keys

### Everywhere

| Key | Does |
| --- | --- |
| `Ctrl+1`, `Ctrl+2`, `Ctrl+3` | Music, queue, players |
| `Ctrl+4` | The player's controls |
| `Alt+Home` | The start screen |
| `F6`, `Shift+F6` | Next area, previous area |
| `Ctrl+F` | Search |
| `Ctrl+Shift+F` | Filter |
| `Ctrl+Shift+S` | Sort |
| `F5` | Refresh |
| `F7`, `F8`, `F9` | Previous track, play or pause, next track |
| `Shift+F7`, `Shift+F8`, `Shift+F9` | Skip back, stop, skip forward |
| `Ctrl+Up`, `Ctrl+Down`, `Ctrl+M` | Volume up, volume down, mute |
| `Ctrl+T` | Say what's playing |
| `Ctrl+Shift+D` | Add what's playing to the favorites |
| `Ctrl+H` | Shuffle |
| `Ctrl+P` | Control the next player |
| `Ctrl+J` | Join another player |
| `Ctrl+G` | Players in the group |
| `Ctrl+,` | Preferences |
| `Ctrl+W` | Hide to the notification area |
| `Ctrl+Q` | Exit |

### On an item

| Key | Does |
| --- | --- |
| `Enter` | Open, or play a track |
| `Backspace`, `Alt+Left` | Go back |
| `Ctrl+Enter` | Play |
| `Ctrl+Shift+Enter` | Play next |
| `Shift+Enter` | Add to the queue |
| `Ctrl+D` | Add to or remove from the favorites |
| `Ctrl+L` | Add to a playlist |
| `Delete` | Remove from the queue or playlist, or remove a playlist |
| `Alt+Up`, `Alt+Down` | Move, in the queue or a playlist |
| `Shift+F10` | Context menu |

### On a player

| Key | Does |
| --- | --- |
| `Enter` | Control it |
| `Space` | Play or pause it |
| `Shift+F10` | Context menu |

## The name

Monsun is the monsoon, from the Portuguese *monção*: the wind sailors waited for to carry them across the
ocean. This one carries your music around the house.
