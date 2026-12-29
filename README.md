# Monsun

An accessible native [Music Assistant](https://www.music-assistant.io/) client and
[Sendspin](https://github.com/Sendspin/spec) player for Windows and macOS. It is written in Rust with
[wxDragon](https://github.com/AllenDang/wxDragon), so its controls are the system's own, and made to work
well with screen readers.

**To use it, read the [manual](docs/manual.md)**, also in
[European](docs/manual.pt-PT.md) and [Brazilian Portuguese](docs/manual.pt-BR.md). This page is for developers.

## Getting the installer

There are no published releases yet: [build it](#building). The files go to `dist`:

- Windows: `monsun-<version>-setup.exe`
- macOS: `monsun-<version>-macos-<arch>.dmg`

## Building

### Windows

Needs Rust, Visual Studio 2022 with the C++ tools and CMake, and [NSIS](https://nsis.sourceforge.io/) for
the installer.

```
cargo build --release
powershell -ExecutionPolicy Bypass -File installer\package.ps1
```

### macOS

Needs Rust, Xcode (or its command line tools) and CMake.

```
cargo build --release
installer/package-macos.sh
```

The app is signed with the first Developer ID Application, or else Apple Development, identity in your
keychain, so that macOS takes each new build for the same app and doesn't ask again to let it read the
saved sign-in. Without one it is signed ad hoc. `installer/package-macos.sh --help` tells how to choose the
identity and how to make one app for both Intel and Apple silicon.

## Testing

`cargo test` runs the unit tests.

`tests/server.rs` also runs against a real server when `MONSUN_TEST_SERVER`, `MONSUN_TEST_USER` and
`MONSUN_TEST_PASSWORD` are set. Use a throwaway one: the test plays its music. Monsun is made and tested
against Music Assistant 2.11.3.

## Running

| Option | Does |
| --- | --- |
| `--tray` | Starts hidden in the notification area, or the macOS menu bar, as at sign-in |
| `--exit` | Closes the running copy, and waits until it has |
| `--help` | Lists the options |

| Variable | Does |
| --- | --- |
| `MONSUN_CONFIG_DIR` | A folder for the settings and logs, to run a second copy with its own |
| `MONSUN_SILENT=1` | Runs the player without opening a sound device |

| | Windows | macOS |
| --- | --- | --- |
| Settings | `%APPDATA%\Monsun\config` | `~/Library/Application Support/Monsun` |
| Logs | `%LOCALAPPDATA%\Monsun\data\logs` | `~/Library/Application Support/Monsun/logs` |
| Sign-in | Credential Manager | Keychain |

## Translations

The app's texts are in English in the code, inside the macros of `src/i18n.rs`, and in Portuguese in
`po/pt_PT.po` and `po/pt_BR.po`. A new text needs a translation in both, with the same names in braces and an
access key (`&`) that nothing else in its menu or dialog has. `cargo test` tells which are missing or wrong.
Editors such as [Poedit](https://poedit.net/) open these files.

The installer's texts are in `installer/monsun.nsi`, and the macOS permission text in
`installer/package-macos.sh`.

## Where things are

| Path | Has |
| --- | --- |
| `src/api.rs`, `src/session.rs` | The connection to the server, its commands and events |
| `src/auth.rs`, `src/secrets.rs`, `src/discovery.rs` | Signing in, keeping the sign-in, finding servers |
| `src/player.rs` | This computer's Sendspin player |
| `src/model.rs`, `src/library.rs`, `src/order.rs`, `src/rows.rs` | What the server sends, the lists, their orders, and what rows say |
| `src/i18n.rs`, `po` | The language, and the translations |
| `src/ui` | The window, menus and dialogs. `commands.rs` has every command and its key |
| `src/platform` | What Windows and macOS each do their own way, behind the same names. The only place for system code |
| `installer` | Packaging for both systems |

Run `cargo fmt` and `cargo clippy --all-targets` before committing.

## License

[MIT](LICENSE)
