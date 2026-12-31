# Monsun

An accessible native [Music Assistant](https://www.music-assistant.io/) client and
[Sendspin](https://github.com/Sendspin/spec) player for Windows and macOS. It is written in Rust with
[wxDragon](https://github.com/AllenDang/wxDragon), so its controls are the system's own, and made to work
well with screen readers.

There is also an app for iPhone and iPad, in SwiftUI, on the same Rust core: see [iOS](#ios).

**To use it, read the [manual](docs/manual.md)**, also in
[European](docs/manual.pt-PT.md) and [Brazilian Portuguese](docs/manual.pt-BR.md). This page is for developers.

## Getting the installer

Download it from the [latest release](https://github.com/ragb/monsun/releases/latest):

- Windows: `monsun-<version>-setup.exe`
- macOS: `monsun-<version>-macos-universal.dmg`, for Apple silicon and Intel

GitHub only builds them for releases, and for pull requests that change the packaging, which keep both for 14 days
as artifacts of their [Release run](https://github.com/ragb/monsun/actions/workflows/release.yml). To make them
yourself, see [Building](#building): the files go to `dist`.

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

### iOS

The app in `ios/` is SwiftUI, on monsun-core through a small bridge (`ffi/`, monsun-ffi) whose Swift side
[UniFFI](https://mozilla.github.io/uniffi-rs/) makes. It controls Music Assistant's players and queues,
browses and searches the library, plays on the device itself as a Sendspin player, also with the screen
locked, and has App Intents for Siri, Shortcuts and Spotlight. It needs iOS 26.

Needs Xcode, [XcodeGen](https://github.com/yonaskolb/XcodeGen) (`brew install xcodegen`) and rustup with
the iOS targets (`rustup target add aarch64-apple-ios aarch64-apple-ios-sim`).

```
ios/build-core.sh       # the Rust part, as ios/MonsunCore.xcframework, and its Swift bindings
cd ios && xcodegen      # writes Monsun.xcodeproj
open Monsun.xcodeproj
```

Run `build-core.sh` again after changing the Rust code. To run it on a device, choose your team under
Signing & Capabilities in Xcode. The texts are in `ios/Monsun/Localizable.xcstrings`, the Siri phrases in
`AppShortcuts.xcstrings`, both with Portuguese from Portugal and from Brazil.

## Testing

`cargo test` runs the unit tests of both crates.

`core/tests/server.rs` also runs against a real server when `MONSUN_TEST_SERVER`, `MONSUN_TEST_USER` and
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

The app's texts are in English in the code, inside the macros of `core/src/i18n.rs`, and in Portuguese in
`po/pt_PT.po` and `po/pt_BR.po`. A new text needs a translation in both, with the same names in braces and an
access key (`&`) that nothing else in its menu or dialog has. `cargo test` tells which are missing or wrong.
Editors such as [Poedit](https://poedit.net/) open these files.

The installer's texts are in `installer/monsun.nsi`, and the macOS permission text in
`installer/package-macos.sh`.

## Releasing

1. In a pull request, set `version` in `Cargo.toml`, and run `cargo check` so that `Cargo.lock` has it too.
2. Once it's merged, tag that commit of `main`:

   ```
   git tag v0.2.0
   git push origin v0.2.0
   ```

3. The Release workflow checks that the tag is the version, builds both installers and makes a draft
   [release](https://github.com/ragb/monsun/releases), with the merged pull requests in its notes.
4. Try the installers, edit the notes and publish it.

A version with a suffix, such as `0.2.0-rc1`, becomes a pre-release. What every release says about installing is
in `.github/release-notes.md`.

## Where things are

The repository is a Cargo workspace of three crates. `core` (monsun-core) is everything without a window,
which both apps share; it doesn't depend on wxWidgets. The root crate is the desktop app, built on it, and
`ffi` (monsun-ffi) is core for Swift, for the iOS app.

| Path | Has |
| --- | --- |
| `core/src/api.rs`, `core/src/session.rs` | The connection to the server, its commands and events |
| `core/src/auth.rs`, `core/src/secrets.rs`, `core/src/discovery.rs` | Signing in, keeping the sign-in, finding servers |
| `core/src/player.rs` | This device's Sendspin player |
| `core/src/model.rs`, `core/src/library.rs`, `core/src/order.rs`, `core/src/rows.rs` | What the server sends, the lists, their orders, and what rows say |
| `core/src/live.rs` | The players and queues as the server last said, and how players group |
| `core/src/config.rs`, `core/src/logging.rs` | The settings, and the log |
| `core/src/i18n.rs`, `po` | The language, and the translations |
| `src/ui` | The window, menus and dialogs. `commands.rs` has every command and its key |
| `src/platform` | What Windows and macOS each do their own way, behind the same names. The only place for system code |
| `installer` | Packaging for both systems |
| `ffi` | monsun-core for Swift: plain records, a session that keeps the players up to date, and the commands |
| `ios/Monsun` | The iOS app: `Model` (state, sign-in, lock screen), `Views`, and `Intents` for Siri and Shortcuts |

Run `cargo fmt` and `cargo clippy --all-targets` before committing.

When `Cargo.lock` changes, run `python installer/notices.py` too. It writes the licences of the libraries in
Monsun to `THIRD-PARTY-NOTICES.txt`, which both installers include, and stops at a licence it doesn't know.

## License

[MIT](LICENSE). The libraries in Monsun have their own licences, in
[THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).
