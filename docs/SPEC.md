# Binbo: Build Spec (v1)

## 1. What Binbo is
A lightweight, fast, reliable Windows desktop app that manages several cloud drives in one place (Google Drive, MEGA, Koofr and Backblaze B2): browse them, see storage, show several as one, and keep local folders synced with folders in them. It is a GUI on top of rclone. It is NOT a new sync engine.

Personal-use project first. Non-goals for v1: collaboration features, Google Docs/Sheets editing or export, cross-account search, mobile, web version.

## 2. Platforms
- Windows 10/11 first.
- Linux later. Keep ALL OS-specific code (paths, autostart, mounting, tray, credential storage) in one module `src-tauri/src/platform/` behind a trait, with a Windows implementation.

## 3. Stack (all free/open source)
- Tauri 2 (Rust backend, system webview)
- React + TypeScript + Vite frontend (plain CSS variables for theming, no heavy UI kit)
- rclone bundled as a Tauri sidecar, run as `rclone rcd`
- SQLite for app state
- Fonts self-hosted in the app bundle (no runtime requests to Google Fonts)

## 4. Architecture
- Backend spawns `rclone rcd` bound to 127.0.0.1 on a random free port, with a random user/password generated on every launch. The RC port is never exposed beyond localhost.
- Frontend talks to rclone only through one typed API layer (`src/api/rclone.ts`).
- Single instance only: a second launch focuses the existing window.
- If rclone crashes, restart it and surface an error.
- For Google, the user supplies their OWN Google OAuth client ID and secret (Settings), never rclone's shared default.
- Sign-in runs as a one-off `rclone authorize`, with the client in its environment, and the token it prints is saved through the rc API. Google refuses embedded webviews, so the link opens in the user's own browser: as a small window over Binbo when the default browser can open one (Chrome, Edge, Brave, Vivaldi), otherwise as a normal tab. Closing that window cancels the sign-in. The page shown at the end is Binbo's own (`sign_in_page.html`).
- Accounts have a `provider`: "gdrive", "mega", "koofr", "backblaze", or "combined". Only Google has a sign-in page. For the others the details are typed in Binbo and kept in the encrypted rclone config: email, password and an optional two-step code for MEGA, email and an app password for Koofr, an application key and bucket name for Backblaze B2. "filen" was offered in 1.5.0 and "pcloud" and "box" in 1.4.0: a drive added then keeps working, but cannot be added or signed in again.
- A Backblaze drive is two rclone remotes: a `b2` remote with the key and an `alias` into the bucket. Removing a folder uses `operations/delete`, never `purge`, which would delete every version for good. Empty folders are held by a `.bzEmpty` file that listings hide and syncs skip. It reports no free space and cannot join a combined drive.
- The search box lists the whole drive (`list_everything`) and filters it in the window.
- One rclone engine serves every drive, limited to 40 requests a second without bursts, which is what Koofr asks for.
- Uploads look at the destination folder and the free space at most every 5 seconds, not before each file (`Uploads` in `combined.rs`).
- A combined drive is a list of member accounts. Browsing and changes ask each member and merge the answers (`combined.rs`), because rclone's `union` does not say which drive holds a file and is silent about one that does not answer. Syncing uses `union`, through a connection string, after checking that every member answers. A mounted combined drive uses it without that check, so a member that goes quiet just disappears from the letter; the mount dialog says so.

## 5. Data model (SQLite)
- Account: id, display_name, rclone_remote_name, provider, color_slot (0-3, cycles), created_at, email (the address signed in with, filled in after sign-in)
- CombinedMember: member_id, combined_id. A drive is in one combined drive at most.
- FolderPair: id, account_id, local_path, remote_path, mode ("one_way_up" | "one_way_down" | "two_way"), skip_gdocs (bool, default true), schedule ("manual" | "hourly" | "daily", default manual), enabled, last_run_at, last_status
- SyncJob: id, pair_id, started_at, finished_at, status, files_added, files_updated, files_trashed, bytes, error_summary
- Settings: key/value (client id, client secret reference, theme, startup, tray, close_to_tray, notify_on_review, max_transfers, speed_limit, mass_delete_limit_pct, welcomed, auto_update, sync_without_asking, daily_run, daily_run_at, start_hidden, tried_update)

## 6. Safety rules (hard requirements)
1. One-way is the default. Two-way is opt-in per pair, tagged "Advanced", with a warning, and uses `--resilient`. Check that the bundled rclone version supports the conflict options (copy both and rename one as a conflict copy); if not, say so in the UI.
2. Every new pair's first sync is a dry run the user must review. Dry runs use `--dry-run`.
3. Deletions always go to the trash of the drive (for Google, rclone `--drive-use-trash`, the default). Never permanent delete. Files deleted from the local side by a down-sync go to the Recycle Bin.
4. If a dry run contains any deletions, require confirmation: a checkbox for normal cases.
5. Mass-delete protection: if deletions exceed the user's limit (10 / 20 / 30% of the pair's files, default 20%), pause and require typing `DELETE <n>`. Also pass rclone's `--max-delete` where supported as a second layer.
6. Google-native files (Docs, Sheets, Slides) are skipped in sync (`--drive-skip-gdocs`), counted in the summary, and still shown in the browser with "Open in browser".
7. Never log tokens or secrets. Protect the rclone config (rclone config encryption and/or the OS credential store).
8. Crash safety: an interrupted sync must resume cleanly and never leave inconsistent state.
9. A combined drive is only changed or synced when every member answers. Otherwise a silent member would look like deleted files.
10. MEGA and combined drives are one-way only: MEGA keeps no edit times, which two-way sync needs.
11. Rate limits: back off on Google throttling. Default 8 concurrent transfers, adjustable 1-16.

## 7. Design system

### Typography
- Headings and big numbers: **Young Serif** (400)
- Interface text: **Schibsted Grotesk** (400, 500, 600, 700)
- Wordmark: "binbo" lowercase, Young Serif 400 in the app header, Schibsted Grotesk 700 with letter-spacing -0.04em elsewhere
- Paths and the confirmation phrase: system monospace (ui-monospace, Consolas)
- Labels/eyebrows: 11px, weight 600, uppercase, letter-spacing 0.14em, muted color
- Use `font-variant-numeric: tabular-nums` for sizes and counts

### Color tokens

| Token | Light | Dark |
|---|---|---|
| ground (window) | #F5F1D6 | #0F1A2E |
| panel | #FFFEF6 | #16233B |
| ink | #14213D | #EEF3FF |
| muted | #47557A | #A9B7D6 |
| rule | #DAD6A8 | #2A3A5C |
| rule2 (strong border) | #B3B27F | #41567F |
| accent | #2F6FDB | #6FA1F5 |
| accentText | #1F4FB0 | #8DB6FF |
| onAccent | #FFFFFF | #0A1530 |

Semantic pills:
- Add (green): bg #D5EBDD / ink #1F6B3C; dark bg #1A3B2A / ink #7FDDA6
- Update (blue): bg #D8E6FB / ink #1F4FB0; dark bg #1B2D55 / ink #8DB6FF
- Trash (yellow): bg #FBEBB3 / ink #5C4100; dark bg #4A3D12 / ink #F5D26B
- Warning banner: bg #FBEBB3, border #C98A00, ink #3D2B00; dark bg #4A3D12, border #F5C531, ink #FBEFC4
- Problem badge: #C2362B

### Drive colors (assigned by account order, cycling)
| Slot | Name | Light solid | Light tint | Text on solid | Dark solid | Dark tint | Dark text on solid |
|---|---|---|---|---|---|---|---|
| 0 | blue | #2F6FDB | #D8E6FB | #FFFFFF | #6FA1F5 | #1B2D55 | #0A1530 |
| 1 | green | #1F7A45 (tab) / #2E9E5B (folder icon) | #D5EBDD | #FFFFFF | #5FCB8A | #1A3B2A | #08210F |
| 2 | yellow | #F2B705 | #FBEBB3 | #2B2100 | #F5C531 | #4A3D12 | #2B2100 |
| 3 | sky | #4DA3E8 | #D6EAF9 | #0B1B33 | #79BFF0 | #1B3A52 | #0B1B33 |

### Shape language
- Main panel radius: `0 24px 24px 24px` when under a tab, otherwise `6px 22px 22px 22px`. The square top-left corner is intentional.
- Cards: 14-18px. Pills and buttons: fully rounded (999px). Inputs: 10px.
- Panel top band: 4-5px in the active drive's color.
- Shadow (light): `0 18px 40px -26px rgba(20,33,61,0.45)`; dark: `0 24px 48px -28px rgba(0,0,0,0.7)`.
- Dashed borders (1.5px) for "pair" cards and selected-file panels.

### Folder tabs (drive switcher)
- One tab per drive, shaped like a file-folder tab: `clip-path: polygon(0 100%, 0 14px, 12px 0, calc(100% - 30px) 0, 100% 100%)`
- Tabs overlap by 16px (negative margin-left). The active tab sits 4px lower, uses the drive's solid color, and joins the panel below. Inactive tabs use the drive's tint.
- Each tab shows: name, "X GB free", and a 4px storage bar.
- Left padding 24px, right padding 42px, min-width 150px.

### Drives are always shown as small folder icons
Wherever a drive appears with a color marker (account chooser, tray drive grid), use a small folder icon in the drive color, never a dot or square. The only exception is the Settings sidebar, whose small squares mark sections, not drives.

Folder icon (viewBox `0 5 30 26`):
```svg
<path d="M2 9a2 2 0 0 1 2-2h8l3 3h11a2 2 0 0 1 2 2v16a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2z" fill="DRIVE_COLOR"/>
<path d="M2 15h26v12a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2z" fill="#fff" fill-opacity=".28"/>
```

### File-type icons
Each file gets an icon by type (viewBox `0 0 30 36`): document sheet with a folded corner, a glyph, and the file ending (JPG, PNG, ZIP, RAR, PDF) printed on it. Google-native files are drawn hollow. Folders take the color of the drive they are shown in. Colors are in `src/styles/tokens.css`; the main ones (light / dark):
- folder: #F2B705 / #F5C531 (glyph #2B2100)
- document (docx, gdoc): #2F6FDB / #6FA1F5 (lines)
- spreadsheet (xlsx, csv, gsheet): #1F7A45 / #5FCB8A (grid)
- pdf: #C23B2E / #F08277 (bookmark)
- archive (zip): #C98A00 / #E0A81B (zipper)
- video: #14758C (play triangle)
- image, audio, slides, code, program: each has its own color and glyph; RAR is drawn apart from ZIP
- design file (fig): #6FA21A (three circles)
- anything else: neutral sheet with no glyph

Sheet body: `M5 2h14l8 8v22a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2z`; fold: `M19 2v6a2 2 0 0 0 2 2h6z` with white at 45% opacity.

### Theme
Light and dark, switchable in Settings (System / Light / Dark). System follows Windows.

## 8. Logo
A storage box with three documents inside. Use the mark alone for the app icon, tray, taskbar and window icon. Use mark + wordmark in the app header.

Light version:
```svg
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">
  <g transform="translate(16 8) rotate(-9 13 50)">
    <path d="M0 4a4 4 0 0 1 4-4H17L26 9V48a4 4 0 0 1-4 4H4a4 4 0 0 1-4-4Z" fill="#2E9E5B"/>
    <path d="M17 0V6a3 3 0 0 0 3 3H26Z" fill="#fff" fill-opacity=".5"/>
    <path d="M6 18H20M6 24H20M6 30H14" stroke="#fff" stroke-opacity=".85" stroke-width="2.2" stroke-linecap="round" fill="none"/>
  </g>
  <g transform="translate(58 8) rotate(9 13 50)">
    <path d="M0 4a4 4 0 0 1 4-4H17L26 9V48a4 4 0 0 1-4 4H4a4 4 0 0 1-4-4Z" fill="#9CC0F7"/>
    <path d="M17 0V6a3 3 0 0 0 3 3H26Z" fill="#fff" fill-opacity=".55"/>
    <path d="M6 18H20M6 24H20M6 30H14" stroke="#1F3A8A" stroke-opacity=".7" stroke-width="2.2" stroke-linecap="round" fill="none"/>
  </g>
  <g transform="translate(37 2)">
    <path d="M0 4a4 4 0 0 1 4-4H17L26 9V48a4 4 0 0 1-4 4H4a4 4 0 0 1-4-4Z" fill="#F2B705"/>
    <path d="M17 0V6a3 3 0 0 0 3 3H26Z" fill="#fff" fill-opacity=".55"/>
    <path d="M6 18H20M6 24H20M6 30H14" stroke="#2B2100" stroke-opacity=".65" stroke-width="2.2" stroke-linecap="round" fill="none"/>
  </g>
  <rect x="12" y="46" width="76" height="46" rx="7" fill="#2F6FDB"/>
  <rect x="8" y="40" width="84" height="12" rx="6" fill="#1F3A8A"/>
  <rect x="38" y="64" width="24" height="7" rx="3.5" fill="#fff" fill-opacity=".9"/>
</svg>
```
Dark version colors: box body #6FA1F5, rim #4A73D8, left file #5FCB8A (its text lines #08210F), middle file #F5C531, right file #B9D3FA. In the dark UI the header mark uses the dark colors; on a dark rounded tile (#14213D) for the app icon.
Generate `.ico`/`.png` sizes with `tauri icon` from the SVG. At 16-20px the text lines disappear but the folded corners still read; check the tray icon on real Windows backgrounds.

## 9. Screens

All screens: a dark navigation bar that stays at the top, with the mark + "binbo" wordmark, the sections as folder tabs (the open one joins a strip of page under the bar; Sync pairs carries a count of pairs to look at), total free space beside one file per drive filled as far as the drive is (it opens Drives) and a theme toggle. The window never bounces past the ends of a scroll. Then drive tabs where relevant, panels with the tab-continuity radius, and Young Serif titles with a 56x5px accent bar in the drive color.

### 9.1 File browser (main screen)
- Drive tabs across the top (see Folder tabs). Switching tabs switches the drive.
- Wherever a drive is named (tabs, folder header, details panel, drive cards, pair routes, New pair), the address signed in with is shown with it. rclone cannot report it, so the backend asks the service with the account's token and keeps the answer in the Account table.
- A combined drive has one tab in place of its members'. Its list has a "Kept in" column with the folder icon and name of the drive holding each file, or just the icons for a folder on several. A member that does not answer is named in a notice above the list.
- Panel top band in the active drive's color.
- Left column: breadcrumb (`Drive / Folder`), Upload (primary) and New folder buttons, Young Serif folder title with accent bar, then a table: file-type icon, name (clickable), size (right-aligned, tabular numbers), changed. The headings sort, folders always first, and a field above filters by name. Folders show an item count instead of a size. The highlighted row has a tinted background and 10px radius.
- Right column (min 280px): a dashed "Selected" card with name, a type pill, size, changed, location, and sync status ("Synced with <local path>" or "Not synced" or "Skipped by sync"). Below it: Download (primary), Rename, Move to…, Move to trash (yellow-toned).
- Google-native files: no Download, an "Open in browser" button instead.
- Preview: double-click, Enter or the Preview button shows images, PDFs, video, audio and text in a dialog, with arrows to the next file. Bytes come through a `preview` URL scheme handled by the backend, which reads from rclone's own file server (`--rc-serve`), so the RC port and password never reach the webview. HTML and SVG are never served. Images up to 40 MB, PDFs up to 60 MB; video and audio stream. A file that shares its name with another in the folder cannot be asked for by path, so its bytes come from the Drive API by file ID.
- Shared names in every action: rclone addresses items by path, so for an item whose name is shared the browser sends its Drive ID. Rename, Move and Move to trash then go through the Drive API (`files.update`, trash sets `trashed`, so it still lands in the Drive trash), followed by `fscache/clear` so rclone's cached path-to-ID map is not stale. A download uses rclone's `backend copyid`. A shared-name folder has to be renamed before it can be downloaded.
- No scrollbars are drawn anywhere.
- Footer note under the list: item count.
- Selecting: a checkbox on each row, one in the heading and a Select all button, both over all pages of what the filter shows. A click picks one row, Ctrl+click adds one, Shift+click or Shift+arrow a range. Ctrl+A picks all, Esc none. Changing the filter clears the selection.
- With several picked, the right column shows how many, their size and drives, and offers Download, Move to… and Move to trash. Changes carry on past an item that fails and can be stopped; the dialog then stays open on what is left. Downloads go into a chosen folder through the transfer queue, each under a name nothing there has.
- A folder of a combined drive that holds a file with the same path on two drives is not downloaded whole, as the copy has room for one of them. Going down, a sync takes one and the review says how many there are.
- Moving between accounts is v1.x.
- **Trash:** a button in the toolbar opens the drive's trash in place of its files, with the same list, filter and selection, and one action, Restore. Nothing there deletes for good. Google Drive and Koofr are asked directly (`trash.rs`). MEGA and Backblaze get a line with a button to their site. A combined drive shows the trash of all its parts. Only what was trashed itself is listed, not what went along inside a folder. Google does not say when a file was trashed, so its date is the last change; Koofr gives the date of deletion.

### 9.2 New folder pair
Four numbered cards (numbers in accent color, Young Serif):
1. **Which drive?** One button per account: folder icon in the drive color, name, "X GB free". Selected = 2px accent border + tinted fill.
2. **Which folders?** Two labeled inputs ("On this PC" and "In <drive>") each with a Browse button.
3. **Which direction?** Three cards: One-way up (tag "Default"), One-way down (tag "Safe"), Two-way (tag "Advanced"). Each shows two small folder icons joined by an arrow (up →, down ←, two-way ↔). Folder colors alternate between the three drive colors across the cards. Two-way is off for MEGA and combined drives. A drive with MEGA in it shows a note that edits are noticed by size only.
4. **Options:** switch "Skip Google Docs, Sheets and Slides" (on by default, only with Google in the drive); "Ask before removing anything" (locked, "Always on"); "Check for changes" chips: Manual only (default) / Every hour / Every day.

Right column: an "In plain words" card with a Young Serif sentence built from the choices (e.g. "Documents\Thesis on this PC is sent up to University /Thesis."), and short label and value lines for what happens to removed and edited files, Docs/Sheets handling and schedule. Under it: **Preview changes** (primary), **Save without syncing**, and the note "Nothing syncs before your review".

### 9.3 Dry-run preview
- Breadcrumb `Sync pairs / <local path> / Review`, eyebrow "Dry run · nothing has changed yet", title "Review before syncing".
- Pair strip: this-PC path, direction pill, drive path, file count.
- Three summary tiles with a 5px colored top edge: To add (green), To update (blue), To move to cloud trash (yellow), each with a big count and "files · size".
- Mass-delete state: when deletions exceed the limit, the trash tile gets a thicker yellow border and a banner (role=alert) reads: "Sync paused by the safety check. N of M files would be removed from the drive. That is X%, above your 20% limit. Was the folder on this PC moved or emptied? Check <path> before you go on."
- "What will change": filter chips (All / Add / Update / Trash with counts), then rows: file-type icon, name, a detail line ("New on this PC", "Newer on this PC", "Missing on this PC · goes to cloud trash"), an action pill, and a size. Footer note "Showing X of Y changes."
- Confirm bar:
  - Normal case with deletions: checkbox "I understand N files will move to the cloud trash." How long it keeps them differs by service, so only the Google trash dialog says 30 days. The sync button stays disabled until it is ticked.
  - Mass-delete case: input requiring `DELETE <n>` (case-insensitive) before the sync button enables.
  - Buttons: Cancel, Back to pair settings, **Sync N changes** (primary, disabled until confirmed).

### 9.4 Settings
Left nav (small colored squares are section markers, not folders, and stay as squares), cards with a colored top edge:
- **Setup checklist:** what a new PC needs, each marked Ready, Needed or Optional: Windows with WebView2, the bundled rclone, a connected account, the user's own Google app (optional without a Google drive), and WinFsp for mounting.
- **Google connection:** Client ID, Client secret (password field), and a "Connected" pill. A collapsible step-by-step guide to creating the client, open until one is saved, with buttons for the Google Cloud pages. The same card shows on the Drives screen while Google is the chosen service, until a client is saved.
- **Safety:** mass-delete limit chips (10% / 20% / 30%, default 20%); "Dry run before the first sync" and "Removed files go to the trash, never for good" shown as "Always on".
- **Speed and limits:** files at the same time (stepper 1-16, default 8); upload speed limit chips (No limit, 1, 5, 10 MB/s).
- **Syncing:** what Sync now does (show the changes first, the default, or start right away when nothing is removed), and an optional daily run at a chosen time. The daily run is a Windows task that opens Binbo hidden with `--daily`, runs every reviewed pair as a scheduled check would, and quits. It stays open only if a pair needs the user. A Binbo already running just syncs.
- **Startup and tray:** switches for Start with Windows, Keep running in the tray, Closing the window hides it to the tray, and Tell me when a sync needs review (off by default).
- **Mounting drives:** WinFsp status box. Installed = green box with a note. Missing = yellow box, a note that everything else works without it, and a button that opens the WinFsp download page. Detect WinFsp at startup.
- **Appearance:** Theme chips: System / Light / Dark.
- **About and help:** "When a new version is out" chips (Ask me, the default / Update by itself), Check for updates (offers Update now when there is a newer version), Show the welcome guide, Open log folder, Copy diagnostics, a Support Binbo link to the tip page, and the note that Binbo talks to its sync engine on this PC only.

### 9.5 Tray menu
A popup above the taskbar tray icon:
- Header with the mark, "binbo", a status line ("Syncing 1 pair · last checked 2 minutes ago" or "Paused"), and a 5px top edge (blue when syncing, grey when paused).
- **Drives:** a 2-column grid of equal cells. Each cell has the drive's folder icon on the left, with the name and "X GB free" stacked beside it. More drives continue the grid onto new rows.
- **Folder pairs:** each row has the local path, a status (Synced, Syncing 63%, Review, Paused) and "<drive> · direction". A syncing pair shows a 5px progress bar.
- **Sync all** (primary) and **Pause all / Resume**. Pausing changes the status line and the tray icon.
- Menu items: Open Binbo, Settings, Quit Binbo ("Stops all syncing").
- **Tray icon states**, which differ by badge shape as well as color: synced (no badge), syncing (blue badge, up arrow), needs your review (yellow badge, exclamation mark), problem (red badge, cross), paused (grey badge, two bars).

### 9.6 First-run guide
A dialog over the main window the first time Binbo opens, until it is closed once (the `welcomed` setting). Three steps, each ticked off from the real state: add a drive, pair a folder, review the first sync. Only the next step has a button, which goes to the screen where it is done. It can be opened again from About and help.

### 9.7 Drives
- One card per drive: name, address, a pill with the service, free space, a storage bar, and Browse files, Rename, Reconnect, Remove.
- A combined drive has a card across the full width, before the others. Its bar has a piece per member, in that drive's color and as wide as the drive is large. In place of Reconnect and Remove it has Choose drives and Separate.
- "Show as one drive" appears once two drives are free to combine.
- "Add to phone" hands chosen drives to the Android app: QR codes first, then an 8 character code to type there. See `docs/ANDROID.md`.
- Add a drive: pick a service (each shows its free plan), name it, sign in.

### 9.8 Wording
Labels before sentences: a pill, a value or an icon where one will do. A sentence is for what the user could regret not knowing.

### 9.9 Updates
Tauri's updater, reading `latest.json` from the latest GitHub release. The installer is signed and the signature is checked before it runs. Binbo looks when it starts and every 24 hours.
- **Ask me:** a dialog with Later and Update now, once per version while Binbo is open, and a Windows notification if the window is hidden.
- **Update by itself:** installs when no sync, transfer or sign-in is running, and only just after starting or while the window is hidden. A Binbo that was hidden in the tray comes back hidden. It asks instead if a drive is mounted, or if that version was already tried and did not take.
- rclone is stopped before the installer runs, since the installer replaces it.

**rclone** keeps itself current between releases of Binbo (`engine_update.rs`), whatever the choice above:
- Once a day the bundled rclone is asked for the newest stable release (`selfupdate --check`). It is taken when it is newer, has the same major version, is at least 7 days old and has not failed here before.
- `selfupdate --output` downloads it into the data folder and checks its signature. The bundled file is never replaced.
- It then has to pass a trial on throwaway folders: start, know every option Binbo sets, upload, list and read on a combined drive, a one-way and a two-way sync, and the start of a sign-in. No account is touched. One that fails is not tried again.
- The newest of the bundled and downloaded ones is chosen each time the engine starts. A running engine is only restarted for it while the window is hidden, nothing is working and no drive is mounted.
- A downloaded one that stops three times within a minute is dropped, and the bundled one takes over.

## 10. Features by phase
**v1 (build now):** everything in section 9; account add/remove; per-drive storage and a combined free-space total; file browser actions; folder pairs with dry run; one-way and opt-in two-way; sync progress, history and cancel; tray and background sync; mounting with WinFsp detection; autostart.
**v1.x (do not build yet, do not block):** cross-account search (SQLite FTS5 index from `rclone lsjson -R`), duplicate finder using Drive hashes, move/copy between accounts, storage balancer, ignore rules, more rclone providers.

## 11. Performance targets
- Idle RAM (app + rclone) under about 100 MB with 3 accounts connected.
- Cold start to a usable window under 2 seconds.
- All rclone calls async with loading states. No polling while the window is hidden, beyond what scheduled sync needs.

## 12. Build order (give Claude Code ONE milestone at a time; verify before the next)
- **M1:** Tauri shell, spawn and stop `rclone rcd` safely, auth with your own client ID, list the root of two accounts.
- **M2:** Account manager, storage dashboard, drive tabs, file browser (read-only first, then actions).
- **M3:** Folder pairs, New pair screen, dry-run preview with the safety rules, one-way sync, progress, history.
- **M4:** Tray, background sync, Settings, autostart, theme.
- **M5:** Mounting with WinFsp detection. Opt-in two-way sync.
- **M6:** Polish, error handling, installer build, tray-icon check on real Windows.

## 13. Testing
Test all sync logic on throwaway folders and a spare Drive account before real data. Cover: name collisions, duplicate Drive filenames, large files, interrupted transfers, token expiry, revoked access, mass-delete protection, and Google-native files being skipped.

## 14. Visual reference
The five approved screens (file browser, new folder pair, dry-run preview in both states, settings, tray menu) are in [design/Binbo Screens.html](design/Binbo%20Screens.html), light and dark. Treat them as the visual target; this spec has the exact values.
