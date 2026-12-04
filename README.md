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

One test is skipped by default because it leaves a few small `binbo-test` files in your
Recycle Bin. Run it after changing down-sync:

```powershell
cargo test --manifest-path src-tauri/Cargo.toml --test sync -- --ignored
```

## Layout
| Path | Contents |
|---|---|
| `src/` | React UI. `src/api/rclone.ts` is its only route to the backend. |
| `src-tauri/src/rclone/` | Starting, supervising and calling `rclone rcd` |
| `src-tauri/src/drive.rs` | File operations on one account, including the no-overwrite checks |
| `src-tauri/src/sync/` | Folder pairs, dry runs, the safety rules, runs, schedules and history |
| `src-tauri/src/desktop.rs`, `tray.rs` | Tray icon and popup, window behaviour, shortcut, notifications |
| `src-tauri/src/preferences.rs` | The settings, their defaults and allowed values |
| `src-tauri/src/platform/` | Everything specific to one operating system |

## Running in the background
Scheduled checks only happen while Binbo is running, in a window or in the tray.
"Start Binbo with Windows" records the program that is running when you turn it on, so
turn it on from an installed build: a development build needs the dev server.

## Where data lives
`%LOCALAPPDATA%\app.binbo.desktop` holds the database, logs and the encrypted rclone config.
The config password and Google client secret are in Windows Credential Manager.
