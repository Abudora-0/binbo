// Puts rclone's own Android build where Gradle packs it into the APK. The download is
// kept in src-tauri/binaries and checked against a pinned hash.
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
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
  {
    abi: "arm64-v8a",
    file: "rclone-android-21-armv8a.gz",
    sha256: "2943b50c27955f5681fadd7d55442eb0854d22528b4a264257233c9c87664ab5",
  },
  {
    abi: "armeabi-v7a",
    file: "rclone-android-21-armv7a.gz",
    sha256: "8b873a7e1c0a0b001ed5eca87bc600dd506fd48f4ff88705657b3bf9dc88daa7",
  },
];
// The architectures Tauri can name. Only the ones above can be built.
const ABIS = { x86_64: "x86_64", aarch64: "arm64-v8a", armv7: "armeabi-v7a", i686: "x86" };

const PHONES = ["arm64-v8a", "armeabi-v7a"];

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "src-tauri");

const wanted = ABIS[process.env.TAURI_ENV_ARCH];
if (wanted && !BUILDS.some((build) => build.abi === wanted)) {
  fail(`there is no pinned rclone for ${wanted} yet`);
}

// Left over from a build for another phone, it would be packed in as well.
const libraries = join(root, "gen", "android", "app", "src", "main", "jniLibs");
rmSync(libraries, { recursive: true, force: true });

// Tauri names only the first target of a build, so a phone build gets rclone for both
// kinds of phone. Gradle leaves out the one that was not asked for.
const abis = PHONES.includes(wanted) ? PHONES : [wanted];
for (const build of BUILDS.filter((build) => !wanted || abis.includes(build.abi))) {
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
  const target = join(libraries, build.abi, "librclone.so");
  mkdirSync(dirname(target), { recursive: true });
  writeFileSync(target, gunzipSync(packed));
  console.log(`android-rclone: ${build.abi} ready`);
}

function fail(message) {
  console.error(`android-rclone: ${message}`);
  process.exit(1);
}
