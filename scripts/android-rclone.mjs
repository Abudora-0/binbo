// Puts rclone's own Android build where Gradle packs it into the APK. The download is
// kept in src-tauri/binaries and checked against the hash of the one that was tried.
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { gunzipSync } from "node:zlib";

const VERSION = "1.76.1";
const BUILDS = [
  {
    abi: "x86_64",
    file: "rclone-android-21-x64.gz",
    sha256: "0b26e414ec3d6a65512ada1bf94cf04c2659c6e10547b9d5176dfcbf92fdeb0d",
  },
];
// The architectures Tauri can name. Only the ones above can be built.
const ABIS = { x86_64: "x86_64", aarch64: "arm64-v8a", armv7: "armeabi-v7a", i686: "x86" };

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "src-tauri");

const wanted = ABIS[process.env.TAURI_ENV_ARCH];
if (wanted && !BUILDS.some((build) => build.abi === wanted)) {
  fail(`there is no pinned rclone for ${wanted} yet`);
}

for (const build of BUILDS) {
  const archive = join(root, "binaries", build.file);
  if (!existsSync(archive)) {
    const url = `https://beta.rclone.org/v${VERSION}/testbuilds/${build.file}`;
    const response = await fetch(url);
    if (!response.ok) fail(`${url} answered ${response.status}`);
    mkdirSync(dirname(archive), { recursive: true });
    writeFileSync(archive, Buffer.from(await response.arrayBuffer()));
  }
  const packed = readFileSync(archive);
  if (createHash("sha256").update(packed).digest("hex") !== build.sha256) {
    fail(`${archive} is not the expected file. Delete it and run this again.`);
  }
  // Named like a library, which is what Android unpacks and lets the app run.
  const target = join(root, "gen", "android", "app", "src", "main", "jniLibs", build.abi, "librclone.so");
  mkdirSync(dirname(target), { recursive: true });
  writeFileSync(target, gunzipSync(packed));
  console.log(`android-rclone: ${build.abi} ready`);
}

function fail(message) {
  console.error(`android-rclone: ${message}`);
  process.exit(1);
}
