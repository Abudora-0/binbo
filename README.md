# Binbo

A small Windows desktop app that manages several Google Drive accounts in one place.
It is a GUI on top of [rclone](https://rclone.org/), built with Tauri 2 and React.

- Spec and milestones: [docs/SPEC.md](docs/SPEC.md)
- Google sign-in setup: [docs/GOOGLE_SETUP.md](docs/GOOGLE_SETUP.md)

## Prerequisites
- Node 22 or newer and pnpm
- Rust (stable, MSVC) and the Visual Studio C++ build tools with a Windows SDK
- WebView2 (part of Windows 11)
- rclone 1.68 or newer: `winget install Rclone.Rclone`

## Run
```powershell
pnpm install
pnpm app
```

`pnpm app` copies your installed rclone into `src-tauri/binaries/` (set `RCLONE_PATH` to use
another one) and starts the app in development mode.

## Test
```powershell
pnpm sidecar
pnpm build
cargo test --manifest-path src-tauri/Cargo.toml
```

Two tests are skipped by default because they leave a few small test files in your
Recycle Bin. Run them after changing down-sync or two-way sync:

```powershell
cargo test --manifest-path src-tauri/Cargo.toml --test sync -- --ignored
```

## Build the installer
```powershell
pnpm install
pnpm tauri build
```

The installer is written to `src-tauri/target/release/bundle/nsis/`. It installs for the
current user without admin rights and brings its own copy of rclone. It is not code signed,
so Windows SmartScreen warns the first time: choose "More info", then "Run anyway".

To update, run a newer installer. Uninstalling keeps your drives, pairs and settings unless
you tick the box to delete the application data. Entries in Windows Credential Manager stay
either way.

## Layout
| Path | Contents |
|---|---|
| `src/` | React UI. `src/api/rclone.ts` is its only route to the backend. |
| `src-tauri/src/rclone/` | Starting, supervising and calling `rclone rcd` |
| `src-tauri/src/drive.rs` | File operations on one account, including the no-overwrite checks |
| `src-tauri/src/sync/` | Folder pairs, dry runs, the safety rules, runs, schedules and history |
| `src-tauri/src/mounts.rs` | Mounting a drive as a letter, and mounting it again at start |
| `src-tauri/src/desktop.rs`, `tray.rs` | Tray icon and popup, window behaviour, shortcut, notifications |
| `src-tauri/src/problem.rs` | Plain messages for rclone errors, with credentials masked |
| `src-tauri/src/preferences.rs` | The settings, their defaults and allowed values |
| `src-tauri/src/platform/` | Everything specific to one operating system |

## Two-way sync
Two-way is chosen per pair and runs `rclone bisync`. The first sync only adds files; where
the two copies of a file differ, both are kept and the one on this PC is renamed with a
`.conflict` number. Later, a file edited on both sides is also kept twice.

Scheduled runs only carry new files across. Removing or replacing a file on either side
waits for a review. Files removed or replaced on this PC go to the Recycle Bin, and files
removed in the drive go to the Drive trash. Files ending in `.binbo-partial` are never synced.

## Expired sign-ins
If Google stops accepting a drive's sign-in, choose "Reconnect" on the Drives screen and
sign in with the same Google account. Pairs and their history stay, and each pair waits for
a new review. Reconnecting is also how a drive picks up a changed client ID or secret.

## Mounting drives
Mounting needs [WinFsp](https://winfsp.dev/): `winget install WinFsp.WinFsp`. Everything
else works without it. A mounted drive can be read and written, what you delete there goes
to the Drive trash, and Binbo mounts it again at each start until you unmount it.

## Running in the background
Scheduled checks only happen while Binbo is running, in a window or in the tray. One that
fails or is interrupted is tried again after 15 minutes.
"Start Binbo with Windows" records the program that is running when you turn it on, so
turn it on from an installed build: a development build needs the dev server.

## Where data lives
`%LOCALAPPDATA%\app.binbo.desktop` holds the database, logs, the encrypted rclone config,
the two-way sync history and the cache for files being written to mounted drives.
The config password and Google client secret are in Windows Credential Manager.
