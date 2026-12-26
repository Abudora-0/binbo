// Checks that the website offers the installer that was just built, before pushing it.
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const { version } = JSON.parse(readFileSync(join(root, "package.json"), "utf8"));
const name = `Binbo_${version}_x64-setup.exe`;
const installer = join(root, "src-tauri", "target", "release", "bundle", "nsis", name);
const hash = createHash("sha256").update(readFileSync(installer)).digest("hex");

// The page shows the checksum and the redirects point at the release, so a new build must update both.
const release = `/releases/download/v${version}`;
for (const [file, wanted] of [
  ["index.html", hash],
  ["vercel.json", `${release}/${name}`],
  ["vercel.json", `${release}/Binbo_${version}.apk`],
]) {
  if (!readFileSync(join(root, "site", file), "utf8").includes(wanted)) {
    console.error(`site: site/${file} does not mention ${wanted}`);
    process.exit(1);
  }
}

console.log(`site: ready for ${name}`);
