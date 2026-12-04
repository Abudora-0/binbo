import type { Mode, Outcome, Pair, SyncJob, SyncProgress } from "../../api/rclone";
import { formatChanged, formatSize, plural } from "../../format";

export const MODE_LABELS: Record<Mode, string> = {
  one_way_up: "One-way up",
  one_way_down: "One-way down",
};

export const MODE_ARROWS: Record<Mode, string> = { one_way_up: "→", one_way_down: "←" };

export const remoteLabel = (path: string) => `/${path}`;

/** Where removed files end up, which depends on the direction. */
export const trashName = (mode: Mode) => (mode === "one_way_up" ? "Drive trash" : "Recycle Bin");

export const OUTCOMES: Record<Outcome, { label: string; tone: "good" | "warn" | "bad" | "plain" }> = {
  running: { label: "Syncing", tone: "plain" },
  ok: { label: "In step", tone: "good" },
  failed: { label: "Failed", tone: "bad" },
  cancelled: { label: "Cancelled", tone: "plain" },
  interrupted: { label: "Interrupted", tone: "warn" },
  review: { label: "Needs review", tone: "warn" },
};

export function lastRunText(pair: Pair): string {
  return pair.lastRunAt ? `Last run: ${formatChanged(pair.lastRunAt)}` : "Nothing has synced yet";
}

export function progressText(progress: SyncProgress, mode: Mode): string {
  if (progress.phase === "checking") return "Checking both folders again";
  if (progress.phase === "removing") return `Moving removed files to the ${trashName(mode)}`;
  if (progress.totalFiles === 0) return "Finishing up";
  const done = Math.min(progress.files, progress.totalFiles);
  return `Copying ${done} of ${plural(progress.totalFiles, "file")} · ${formatSize(progress.bytes)}`;
}

export function jobText(job: SyncJob, mode: Mode): string {
  const parts = [
    job.filesAdded && `${job.filesAdded} added`,
    job.filesUpdated && `${job.filesUpdated} updated`,
    job.filesTrashed && `${job.filesTrashed} moved to ${trashName(mode)}`,
    job.bytes && formatSize(job.bytes),
  ].filter(Boolean);
  if (parts.length > 0) return parts.join(" · ");
  return job.status === "ok" ? "Nothing to change" : "";
}
