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
- `scripts/android-rclone.mjs` pins the x86_64, `armv8a` and `armv7a` builds of rclone. The emulator uses the first, real phones the other two (`--target aarch64 armv7`).
Build with `pnpm tauri android build --debug --target x86_64 --apk`, with `JAVA_HOME`, `ANDROID_HOME` and `NDK_HOME` set (NDK r30).

## Step 2, built on 2026-12-25

- Windows: Drives, "Add to phone". The user picks drives, gets QR codes, and then the code to type. The two are never on screen together.
- Phone: "Add from PC" scans each QR code with Google's code scanner, which needs no camera permission, then asks for the code.
- `transfer.rs` does both ends and only accepts the remote types Binbo itself makes. The Google access token is left out, so the phone gets its own.
- A drive scanned again is updated, not doubled. A combined drive goes when all of its members do.
- Tested: the round trip between two rclone configs, and the import on the emulator with made-up drives. The scanner itself could not run there, as Play services could not download it. A real phone has not been tried.
- A phone without Google Play services cannot scan.

## Steps 3 and 4, built on 2026-12-25

- Browse, search across a drive, and preview pictures and text. Anything else opens in another app on the phone.
- Upload, download to `Downloads/Binbo`, new folder, rename, move and trash. The rules and most of the code are the PC's: `files.rs` serves both apps, and the phone reuses the move and trash dialogs.
- rclone cannot open Android's `content://` addresses, so a chosen file is copied into the app's cache first and removed once uploaded. A large upload needs that much free space on the phone.
- A foreground service keeps the app and rclone alive while files are copied. Swiping the app away still stops them.
- Binbo's own calls to Google and Koofr use rustls with the web's root certificates built in.
- Android 10 or newer, so downloads need no storage permission.
- Tested on the emulator against a drive backed by a folder on the phone, with each action above. A request reached Google over HTTPS and was refused for its made-up token. No real drive or phone has been tried since step 1.
- Not there: the trash view (use the service's site or the PC) and picking several items at once.

## Step 5, built on 2026-12-25

- The APK is offered from `site/` at `/android`. Those changes go out with the release that has the APK, not before, or the link is dead.
- The first try on a real phone, a Redmi A3, failed on "Scan QR code" with a Java null error. R8 had removed the constructors Google's scanner creates its parts with; `proguard-rules.pro` keeps them now. Release builds are where R8 runs, so try every button on one. A phone fetches the scanner from Google Play on first use.
- Android's lint is off for release builds.
- With that fixed, the scan, upload, download and search were tried on the Redmi A3 and work.

## 1.7.0, after the first real use (2026-12-26)

- Drives are only signed in on the PC. The phone has no sign-in of its own, only "Add from PC" and "Remove from this phone". A drive whose sign-in stops working is reconnected on the PC and scanned again, which updates it.
- Tapping a PDF, picture or text file shows it in the app. Android's WebView has no PDF viewer, so PDF.js draws the pages, a few at a time. It reads the file from the same `preview` address as pictures, which is why that answers with a CORS header on the phone. Pinching works while a file is shown.
- The phone uses Poppins; the PC keeps its fonts.

## Releasing the APK

There is one APK for both 64-bit and 32-bit ARM phones, so nobody has to know which theirs is. It is about twice the size of a one-kind build. A Redmi A3 is 32-bit.

Android only installs a signed app, and only updates it with one signed by the same key. A lost key or password means uninstalling and adding the drives again, so back both up. The key is never committed.

Made once, by its owner, who is asked for a password:

```powershell
& "D:\DevTools\jdk\jdk-21.0.13.1+2\bin\keytool.exe" -genkeypair -keystore D:\DevTools\binbo-android.jks -alias binbo -keyalg RSA -keysize 4096 -validity 10000 -dname CN=Binbo
```

For each release, after the version bump:

1. `pnpm tauri android build --target aarch64 armv7 --apk`, which leaves `app-universal-release-unsigned.apk` under `src-tauri/gen/android/app/build/outputs/apk/universal/release/`.
2. Sign it, which asks for the password:

```powershell
$env:JAVA_HOME = "D:\DevTools\jdk\jdk-21.0.13.1+2"; & "D:\DevTools\android\build-tools\36.0.0\apksigner.bat" sign --ks D:\DevTools\binbo-android.jks --out Binbo_<version>.apk app-universal-release-unsigned.apk
```

3. Attach `Binbo_<version>.apk` to the GitHub release and set its address in `site/vercel.json`. `node scripts/site.mjs` checks it.

## Approach

Tauri 2 for Android, in this repository. `drive.rs`, `accounts.rs`, `google.rs`, `koofr.rs`, `trash.rs` and the rclone client already hold the safety rules and their tests, so they are reused. The screens are new, made for a phone, with the same colors and icons.

To change:

- Desktop parts (tray, shortcut, mounts, updater, sync) are left out of the Android build.
- `platform/` gets an Android side: secrets in the Android Keystore, rclone from `nativeLibraryDir`.
- No rclone self-update: Android does not run a downloaded program. A new rclone comes with a new APK.
- Android gives picked files as `content://` addresses that rclone cannot open, so their bytes are passed through the app.
- Long uploads and downloads need a foreground service, or Android may stop them.
- Back closes an open dialog, then walks back through the screens, and at the first one leaves the app running. Closing it there crashed the emulator's WebView.

## Add to phone

The PC shows a QR code and a code to type on the phone. What the QR holds is encrypted with a key made from that code (Argon2id). The code is 8 letters and digits made by the PC: a 4 to 6 digit one could be guessed from a photo of the QR. It is shown only on request. Bigger sets are split over several QR codes (four Google drives and a MEGA one take two).

The phone keeps the rclone config encrypted, with its password in the Keystore. A lost phone is cut off at each service: remove Binbo's access in the Google account, change the MEGA password, delete the Koofr app password and the Backblaze key.

## Steps

1. Tauri shell on Android with rclone and the Keystore, listing one drive. Needs the NDK (728 MB download), the Rust targets `aarch64-linux-android` and `x86_64-linux-android` (30 MB each), and Gradle with the Android libraries (several hundred MB). Kept on D:.
2. Add to phone: QR on Windows, scan on the phone.
3. Browse, search, preview.
4. Upload, download, rename, move, trash.
5. The APK on the website. Adding drives on the phone was built too, then taken out again before release.
