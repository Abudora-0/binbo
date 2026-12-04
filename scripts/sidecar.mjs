// Copies a local rclone install into src-tauri/binaries so Tauri can bundle it.
import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const MIN_VERSION = [1, 68];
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

const [major, minor] = execFileSync(target, ["version"], { encoding: "utf8" })
  .match(/rclone v(\d+)\.(\d+)/)
  .slice(1)
  .map(Number);
if (major < MIN_VERSION[0] || (major === MIN_VERSION[0] && minor < MIN_VERSION[1])) {
  fail(`rclone ${major}.${minor} is too old, need ${MIN_VERSION.join(".")} or newer`);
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
