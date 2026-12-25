# Binbo for Android: plan

Drive management only: add, browse, search, preview, upload, download, rename, move, trash. No sync pairs. Removals go to the trash. The APK is offered from `site/`, not the Play Store. The app talks to the drives itself, so the PC can be off.

## Proven on 2026-12-25 (Android 15 emulator, x86_64)

- rclone 1.76.1 runs inside an app, as `rclone rcd` with its rc API, and reaches the internet.
- A Google Drive sign-in made by Binbo on Windows, with the user's own client ID and secret, works there: free space, new folder, upload, list, download (same bytes), move to trash.
- An expired access token is renewed on the phone.

How it was done:

- rclone's own build, `rclone-android-21-x64.gz` from `https://beta.rclone.org/v1.76.1/testbuilds/`. There is one for `armv8a` too. No checksum is published.
- It ships as `lib/<abi>/librclone.so` with `extractNativeLibs="true"` and is run from `nativeLibraryDir`.
- Cleartext HTTP has to be allowed for `127.0.0.1` if Java or the webview calls the rc API. Rust calls are not affected.

Not tried: a real arm64 phone, MEGA, Koofr, Backblaze, signing in on the phone.

## Step 1, built on 2026-12-25 (same emulator)

- The app starts rclone, keeps its config encrypted with a password sealed by the Keystore, and lists drives and folders. Back walks up a folder.
- Checked with a local stand-in drive and a real Google Drive: the app shows its free space and lists its root folder.
- Only the x86_64 rclone is pinned in `scripts/android-rclone.mjs`. A real phone needs the `armv8a` one.
- `reqwest` has no TLS on Android, so Binbo's own calls to Google and Koofr (email, trash, preview) fail there until it is added. Listing goes through rclone and is not affected.

Build with `pnpm tauri android build --debug --target x86_64 --apk`, with `JAVA_HOME`, `ANDROID_HOME` and `NDK_HOME` set (NDK r30).

## Approach

Tauri 2 for Android, in this repository. `drive.rs`, `accounts.rs`, `google.rs`, `koofr.rs`, `trash.rs` and the rclone client already hold the safety rules and their tests, so they are reused. The screens are new, made for a phone, with the same colors and icons.

To change:

- Desktop parts (tray, shortcut, mounts, updater, sync) are left out of the Android build.
- `platform/` gets an Android side: secrets in the Android Keystore, rclone from `nativeLibraryDir`.
- No rclone self-update: Android does not run a downloaded program. A new rclone comes with a new APK.
- Android gives picked files as `content://` addresses that rclone cannot open, so their bytes are passed through the app.
- Long uploads and downloads need a foreground service, or Android may stop them.

## Add to phone

The PC shows a QR code and a code to type on the phone. What the QR holds is encrypted with a key made from that code (Argon2id). The code is 8 letters and digits made by the PC: a 4 to 6 digit one could be guessed from a photo of the QR. It is shown only on request. A few drives should fit in one QR code.

The phone keeps the rclone config encrypted, with its password in the Keystore. A lost phone is cut off at each service: remove Binbo's access in the Google account, change the MEGA password, delete the Koofr app password and the Backblaze key.

## Steps

1. Tauri shell on Android with rclone and the Keystore, listing one drive. Needs the NDK (728 MB download), the Rust targets `aarch64-linux-android` and `x86_64-linux-android` (30 MB each), and Gradle with the Android libraries (several hundred MB). Kept on D:.
2. Add to phone: QR on Windows, scan on the phone.
3. Browse, search, preview.
4. Upload, download, rename, move, trash.
5. Add drives on the phone, then the APK on the website. Google sign-in on the phone uses the desktop client with a `127.0.0.1` reply, which is untested there.
