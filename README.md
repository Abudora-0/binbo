<p align="center">
  <a href="https://binbo-drive.vercel.app"><img src="site/assets/mark.svg" width="120" height="120" alt="Binbo logo: three documents in a blue storage box"></a>
</p>

<h1 align="center">binbo</h1>

<p align="center">Every cloud drive you have, in one Windows app.</p>

<p align="center">
  <a href="https://binbo-drive.vercel.app">Website</a> |
  <a href="https://binbo-drive.vercel.app/download">Download for Windows</a> |
  <a href="https://binbo-drive.vercel.app/android">Get the Android app</a> |
  <a href="https://binbo-drive.vercel.app/docs">Docs</a> |
  <a href="https://binbo-drive.vercel.app/setup">Google setup</a>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/version-1.7.0-2f6fdb" alt="Version 1.7.0">
  <img src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-14213d" alt="Windows 10 and 11">
  <img src="https://img.shields.io/badge/Tauri-2-24c8db?logo=tauri&logoColor=white" alt="Tauri 2">
  <img src="https://img.shields.io/badge/Rust-backend-b7410e?logo=rust&logoColor=white" alt="Rust backend">
  <img src="https://img.shields.io/badge/React-19-149eca?logo=react&logoColor=white" alt="React 19">
  <img src="https://img.shields.io/badge/TypeScript-7-3178c6?logo=typescript&logoColor=white" alt="TypeScript 7">
  <img src="https://img.shields.io/badge/rclone-1.76.1-1f7a45" alt="rclone 1.76.1">
  <img src="https://img.shields.io/badge/price-free-f2b705" alt="Free">
  <img src="https://img.shields.io/badge/license-MIT-2f6fdb" alt="MIT license">
</p>

<p align="center">
  <code>google-drive</code> <code>mega</code> <code>koofr</code> <code>backblaze-b2</code> <code>rclone</code> <code>tauri</code> <code>rust</code> <code>react</code>
  <code>windows</code> <code>file-sync</code> <code>backup</code> <code>multi-account</code> <code>desktop-app</code>
</p>

<p align="center">
  <b>English</b> |
  <a href="docs/i18n/README.ur.md">اردو</a> |
  <a href="docs/i18n/README.hi.md">हिन्दी</a> |
  <a href="docs/i18n/README.es.md">Español</a> |
  <a href="docs/i18n/README.zh-CN.md">简体中文</a> |
  <a href="docs/i18n/README.ar.md">العربية</a> |
  <a href="docs/i18n/README.fr.md">Français</a> |
  <a href="docs/i18n/README.pt-BR.md">Português</a>
</p>

Binbo is for people with a personal Drive, a university one, a work one, and no wish to keep
signing in and out. It also takes MEGA, Koofr and Backblaze B2, and can show several drives as one. Each
drive gets its own folder tab with its address and free space. You can browse the files, preview
them, and keep folders on your PC synced with folders in a drive.
[rclone](https://rclone.org/) does the file work underneath.

## What it does

- Shows several Google Drive, MEGA, Koofr and Backblaze B2 accounts side by side, with the storage used in
  each and the free space across all of them.
- Combines any of them into one drive, with one list of files and one free space figure.
- Sorts a folder by name, size or date.
- Searches a whole drive by name and shows which folder each match is in.
- Uploads, downloads, renames, moves and trashes files, and makes new folders. Google lets two
  files share a name; Binbo still acts on the one you picked.
- Selects one file, a range or a whole folder's worth, then downloads, moves or trashes them together.
- Lists the trash of a Google or Koofr drive and puts back what you pick. For MEGA and Backblaze B2
  it opens their site, as Binbo cannot list what was removed there.
- Previews images, PDFs, video, audio and text. Google Docs, Sheets and Slides open in the browser.
- Syncs folder pairs up, down or both ways, by hand, every hour or every day.
- Shows the changes when you press Sync now, or syncs right away if you prefer, with a progress
  bar for both the check and the copying.
- Can open itself once a day at a time you choose, sync, and close again.
- Does a dry run before a new pair syncs, so you see each file that would be added, updated or
  removed.
- Stops and asks you to type a confirmation when a sync would remove more than 20% of a pair. You
  can set the limit to 10% or 30%.
- Sends removed files to the trash of the drive or the Recycle Bin.
- Keeps its engine, rclone, up to date by itself.
- Keeps running in the tray, with Ctrl Alt B to bring the window back.
- Mounts a drive as a letter in File Explorer, if WinFsp is installed.
- Follows the Windows light or dark theme, or the one you pick.
- Hands your drives to an [Android app](https://binbo-drive.vercel.app/docs#on-your-phone) with a
  QR code, so you can browse, preview, upload and download from your phone with the PC switched off.
- Walks you through the first setup in three steps.
- Looks for a new version when it starts and once a day, then asks you or updates by itself,
  whichever you choose.

## Install

[Download the installer](https://binbo-drive.vercel.app/download) (24 MB) and open it. It installs for the current user without admin rights and includes rclone.
The installer is not code signed yet, so Windows SmartScreen warns you the first time. Choose
"More info", then "Run anyway".

For Google Drive, Binbo signs in with a Google app that you create yourself. It takes about 10
minutes, once. The app shows the steps, which are also in
[docs/GOOGLE_SETUP.md](docs/GOOGLE_SETUP.md). The other services need no such setup.

Binbo updates itself. By default it asks first; Settings, About and help can set it to update
without asking, which it does when no sync or transfer is running and no drive is mounted.
Versions up to 1.1.0 have to be updated by running the newer installer once. Uninstalling keeps your drives, pairs and settings unless you
tick the box to delete the application data. Entries in Windows Credential Manager stay either way.

## How it works

<p align="center">
  <img src="docs/how-it-works.svg" alt="Binbo keeps your Drive sign-ins encrypted on your PC, lists every change before a sync, moves files with rclone after you approve, and sends removed files to the trash.">
</p>

Binbo is the window, and [rclone](https://rclone.org/) moves the files.

1. You sign in to each service. The sign-ins are kept in an encrypted rclone config on your PC, and the password for that config is in Windows Credential Manager.
2. Binbo asks rclone for file lists and free space, and shows each drive in its own tab.
3. When you pair a folder with a drive, Binbo first does a dry run and lists every file it would add, update or remove. Nothing changes until you approve it.
4. After that, the pair syncs by hand, every hour or every day, or in a daily run that opens and closes Binbo. If a sync would remove more than 20% of the pair, it stops and asks.
5. Removed files go to the trash of the drive or to the Recycle Bin.
6. Once a day Binbo asks rclone.org for a newer rclone. It waits until a release is a week old, has rclone's own updater check the signature, and tries it on throwaway folders. If it passes, Binbo uses it from the next start, or sooner while hidden in the tray. If it keeps failing, Binbo goes back to the one it came with.

## Details

### Services

| Service | Sign-in | Worth knowing |
|---|---|---|
| Google Drive | In the browser, with your own Google app | |
| MEGA | Email and password, typed in Binbo | One-way sync only. It keeps no edit times, so a changed file is noticed only when its size changes too. Open a new account once in a browser first. |
| Koofr | Email and an app password, typed in Binbo | You make the app password on Koofr's website. Your normal one does not work in other apps. |
| Backblaze B2 | An application key and a bucket name, typed in Binbo | Removed files are hidden in the bucket and still count as storage. No free space figure, and it cannot be part of a combined drive. |

### Several drives as one

"Show as one drive" on the Drives screen puts two or more drives behind one tab. Nothing is moved or
copied: each file stays where it is, and the list says which drive that is. Folders with the same
name are shown as one.

- A new file goes to the drive with the most room. It has to fit on that one drive, as files are
  never split.
- If a drive does not answer, Binbo says so and shows the rest. Renaming, moving, trashing and
  syncing wait until all of them answer, so half a folder is never mistaken for a whole one.
- Pairs on a combined drive sync one way, up or down.
- "Separate" undoes it. The files stay, but pairs made on the combined drive are forgotten.

### Folders that are not synced

Sync pairs skip folders named `node_modules`, `.venv`, `venv` and `__pycache__`, at any depth, since
they can be rebuilt. Copies already on either side stay where they are and are never removed. A
two-way pair may bring back a deleted folder, empty, while the other side still has one of these
inside it.

### Two-way sync

Two-way is chosen per pair and runs `rclone bisync`. The first sync only adds files. Where the two
copies of a file differ, both are kept and the one on this PC is renamed with a `.conflict` number.
A file later edited on both sides is also kept twice.

Scheduled runs only carry new files across, and removing or replacing a file on either side waits
for a review. Files removed or replaced on this PC go to the Recycle Bin. Files removed in the
drive go to its trash. Files ending in `.binbo-partial` are never synced.

### Expired sign-ins

If a service stops accepting a drive's sign-in, choose "Reconnect" on the Drives screen and sign in
with the same account. Pairs and their history stay, and each pair waits for a new review.
Reconnecting is also how a Google drive picks up a changed client ID or secret.

### Mounting drives

Mounting needs [WinFsp](https://winfsp.dev/) (`winget install WinFsp.WinFsp`). Everything else
works without it. A mounted drive can be read and written, what you delete there goes to the trash
of the drive, and Binbo mounts it again at each start until you unmount it.

### Running in the background

Scheduled checks only happen while Binbo is running, in a window or in the tray. One that fails or
is interrupted is tried again after 15 minutes. "Start Binbo with Windows" records the program that
is running when you turn it on, so turn it on from an installed build. A development build needs the
dev server.

### Where your data lives

`%LOCALAPPDATA%\app.binbo.desktop` holds the database, logs, the encrypted rclone config, the
two-way sync history, a newer rclone if one was downloaded, and the cache for files being written to
mounted drives. The sign-ins, a MEGA
password included, are in that encrypted config. The config password
and the Google client secret are in Windows Credential Manager. Binbo has no server of its own and
collects no analytics.

## Development

You need Node 22 or newer with pnpm, stable Rust (MSVC) with the Visual Studio C++ build tools and
a Windows SDK, WebView2 (part of Windows 11) and rclone 1.76.1 or newer
(`winget install Rclone.Rclone`).

```powershell
pnpm install
pnpm app
```

`pnpm app` copies your installed rclone into `src-tauri/binaries/` (set `RCLONE_PATH` to use another
one) and starts the app in development mode.

### Tests

```powershell
pnpm sidecar
pnpm build
cargo test --manifest-path src-tauri/Cargo.toml
```

Two tests are skipped by default because they leave a few small test files in your Recycle Bin. Run
them after changing down-sync or two-way sync:

```powershell
cargo test --manifest-path src-tauri/Cargo.toml --test sync -- --ignored
```

### Installer

```powershell
pnpm tauri build
```

The installer is written to `src-tauri/target/release/bundle/nsis/`. The build also signs it, so
installed copies can tell a real update from a forged one, and stops with an error without the
private key in `TAURI_SIGNING_PRIVATE_KEY` (its path or contents) and, if it has one,
`TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. The key is not in this repository. Without it, installed
copies can no longer be updated.

### Releasing

Build with the key, write the update manifest, then attach the installer and `latest.json` to a
GitHub release tagged `v` plus the version. Installed copies read `latest.json` from the latest
release, so every release needs one.

```powershell
node scripts/release.mjs
```

### Website

The landing page in [site/](site) is plain HTML, CSS and JavaScript, hosted in the Vercel project
`binbo-drive`. Every push to `main` deploys it, and its download link points at the GitHub release.

For a new version, publish the release first. Then update the version and SHA-256 in
`site/index.html` and the download address in `site/vercel.json`, check them against the build, and
push:

```powershell
node scripts/site.mjs
```

### Layout

| Path | Contents |
|---|---|
| `src/` | React UI. `src/api/rclone.ts` is its only route to the backend. |
| `src-tauri/src/rclone/` | Starting, supervising and calling `rclone rcd` |
| `src-tauri/src/provider.rs` | The services Binbo knows, and what sets each apart |
| `src-tauri/src/drive.rs` | File operations on one account, including the no-overwrite checks |
| `src-tauri/src/combined.rs` | Several drives shown as one |
| `src-tauri/src/sync/` | Folder pairs, dry runs, the safety rules, runs, schedules and history |
| `src-tauri/src/trash.rs`, `koofr.rs` | What is in the trash, and putting it back |
| `src-tauri/src/engine_update.rs` | Fetching a newer rclone and trying it out |
| `src-tauri/src/mounts.rs` | Mounting a drive as a letter, and mounting it again at start |
| `src-tauri/src/desktop.rs`, `tray.rs` | Tray icon and popup, window behaviour, shortcut, notifications |
| `src-tauri/src/problem.rs` | Plain messages for rclone errors, with credentials masked |
| `src-tauri/src/preferences.rs` | The settings, their defaults and allowed values |
| `src-tauri/src/platform/` | Everything specific to one operating system |
| `site/` | Landing page, setup guide, privacy policy and support page |

The build spec and milestones are in [docs/SPEC.md](docs/SPEC.md).

## Contributing

Bug reports, ideas and pull requests are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) explains how to send one, and the [code of conduct](CODE_OF_CONDUCT.md) applies to everyone taking part. Please report security problems the way [SECURITY.md](SECURITY.md) describes.

## Support

Binbo is free and made by one person. If it saves you some time, the
[support page](https://binbo-drive.vercel.app/support) lists ways to help. Bug reports and ideas
are just as welcome in [the issues](https://github.com/Abudora-0/binbo/issues).

## License

Binbo is released under the [MIT License](LICENSE).

## Credits

Binbo is built on [rclone](https://rclone.org/) by Nick Craig-Wood and contributors. Its license
and the font licenses are in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). Binbo is not
affiliated with or endorsed by Google, MEGA, Koofr or Backblaze.
