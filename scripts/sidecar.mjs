// Copies a local rclone install into src-tauri/binaries so Tauri can bundle it.
import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

// Before this one, an upload to Filen that is tried again can leave a damaged file.
const MIN_VERSION = [1, 76, 1];
const TRIPLES = {
  "win32-x64": "x86_64-pc-windows-msvc",
  "linux-x64": "x86_64-unknown-linux-gnu",
};

const triple = TRIPLES[`${process.platform}-${process.arch}`];
if (!triple) fail(`unsupported platform ${process.platform}-${process.arch}`);

const exe = process.platform === "win32" ? ".exe" : "";
const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const target = join(root, "src-tauri", "binaries", `rclone-${triple}${exe}`);

if (!existsSync(target)) {
  const source = process.env.RCLONE_PATH ?? locate();
  mkdirSync(dirname(target), { recursive: true });
  copyFileSync(source, target);
  console.log(`sidecar: copied ${source}`);
}

const version = execFileSync(target, ["version"], { encoding: "utf8" })
  .match(/rclone v(\d+)\.(\d+)\.(\d+)/)
  .slice(1)
  .map(Number);
const at = version.findIndex((part, index) => part !== MIN_VERSION[index]);
if (at >= 0 && version[at] < MIN_VERSION[at]) {
  fail(`rclone ${version.join(".")} is too old, need ${MIN_VERSION.join(".")} or newer. Update it and delete ${target}`);
}

function locate() {
  const command = process.platform === "win32" ? "where.exe" : "which";
  try {
    return execFileSync(command, ["rclone"], { encoding: "utf8" }).split(/\r?\n/)[0];
  } catch {
    fail("rclone not found. Install it (winget install Rclone.Rclone) or set RCLONE_PATH.");
  }
}

function fail(message) {
  console.error(`sidecar: ${message}`);
  process.exit(1);
}
