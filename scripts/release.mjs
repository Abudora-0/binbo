// Writes latest.json, the file installed copies of Binbo read to find an update.
// Upload it to the GitHub release along with the installer.
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const { version } = JSON.parse(readFileSync(join(root, "package.json"), "utf8"));
const bundle = join(root, "src-tauri", "target", "release", "bundle", "nsis");
const name = `Binbo_${version}_x64-setup.exe`;

const manifest = {
  version,
  pub_date: new Date().toISOString(),
  platforms: {
    "windows-x86_64": {
      signature: readFileSync(join(bundle, `${name}.sig`), "utf8"),
      url: `https://github.com/Abudora-0/binbo/releases/download/v${version}/${name}`,
    },
  },
};

writeFileSync(join(bundle, "latest.json"), `${JSON.stringify(manifest, null, 2)}\n`);
console.log(`release: wrote latest.json for ${version} in ${bundle}`);
