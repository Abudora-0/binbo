// Puts the built installer next to the website, ready for `vercel deploy --prod`.
import { createHash } from "node:crypto";
import { copyFileSync, mkdirSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const { version } = JSON.parse(readFileSync(join(root, "package.json"), "utf8"));
const name = `Binbo_${version}_x64-setup.exe`;
const installer = join(root, "src-tauri", "target", "release", "bundle", "nsis", name);
const hash = createHash("sha256").update(readFileSync(installer)).digest("hex");

// The page and the redirect name the file and its checksum, so a new build must update both.
for (const [file, wanted] of [["index.html", hash], ["vercel.json", name]]) {
  if (!readFileSync(join(root, "site", file), "utf8").includes(wanted)) {
    console.error(`site: site/${file} does not mention ${wanted}`);
    process.exit(1);
  }
}

mkdirSync(join(root, "site", "download"), { recursive: true });
copyFileSync(installer, join(root, "site", "download", name));
console.log(`site: copied ${name}`);
