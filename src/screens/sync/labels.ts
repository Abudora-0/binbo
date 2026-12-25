import type { Mode, Outcome, Pair, Schedule, SyncJob, CheckProgress, SyncProgress } from "../../api/rclone";
import { formatChanged, formatSize, plural } from "../../format";

export const MODE_LABELS: Record<Mode, string> = {
  one_way_up: "One-way up",
  one_way_down: "One-way down",
  two_way: "Two-way",
};

export const MODE_ARROWS: Record<Mode, string> = { one_way_up: "→", one_way_down: "←", two_way: "↔" };

export const SCHEDULE_LABELS: Record<Schedule, string> = {
  manual: "Manual only",
  hourly: "Every hour",
  daily: "Every day",
};

export const remoteLabel = (path: string) => `/${path}`;

const TRASH_NAMES: Record<Mode, string> = { one_way_up: "cloud trash", one_way_down: "Recycle Bin", two_way: "trash" };

/** Where removed files end up, which depends on the direction. */
export const trashName = (mode: Mode) => TRASH_NAMES[mode];

export const OUTCOMES: Record<Outcome, { label: string; tone: "good" | "warn" | "bad" | "plain" }> = {
  running: { label: "Syncing", tone: "plain" },
  ok: { label: "Synced", tone: "good" },
  failed: { label: "Failed", tone: "bad" },
  cancelled: { label: "Cancelled", tone: "plain" },
  interrupted: { label: "Interrupted", tone: "warn" },
  review: { label: "Needs review", tone: "warn" },
};

export function lastRunText(pair: Pair): string {
  // "Checked", not "run": a check that finds nothing moves this time but stays out of the history.
  const last = pair.lastRunAt && `Checked ${lower(formatChanged(pair.lastRunAt))}`;
  const next = pair.reviewedAt || pair.schedule === "manual" ? SCHEDULE_LABELS[pair.schedule] : "Waits for your review";
  return [last, next].filter(Boolean).join(" · ");
}

/** "Today" in the middle of a line. */
export const lower = (when: string) => when.replace(/^(Now|Today|Yesterday)$/, (day) => day.toLowerCase());

/** The expected count is a guess, so a check stops short of 100 until it is over. */
export function percentChecked({ looked, expected }: CheckProgress): number | null {
  if (!expected) return null;
  return Math.min(99, Math.round((looked / expected) * 100));
}

export const lookedText = (looked: number) => `${plural(looked, "item")} looked at`;

/** How far a run has got, when that is known. */
export function percentDone(progress: SyncProgress): number | null {
  if (progress.phase === "checking") return percentChecked(progress);
  if (!progress.totalBytes) return null;
  return Math.min(100, Math.round((progress.bytes / progress.totalBytes) * 100));
}

export function progressText(progress: SyncProgress, mode: Mode): string {
  if (progress.phase === "paused") {
    const done = percentDone(progress);
    return done === null ? "Waiting until you resume" : `Stopped at ${done}% until you resume`;
  }
  if (progress.phase === "checking") {
    return progress.looked ? `Checking both folders again · ${lookedText(progress.looked)}` : "Checking both folders again";
  }
  if (progress.phase === "removing") return `Moving removed files to the ${trashName(mode)}`;
  if (progress.totalFiles === 0) return "Finishing up";
  const done = Math.min(progress.files, progress.totalFiles);
  const copied = progress.totalBytes
    ? `${formatSize(Math.min(progress.bytes, progress.totalBytes))} of ${formatSize(progress.totalBytes)}`
    : formatSize(progress.bytes);
  return `Copying ${done} of ${plural(progress.totalFiles, "file")} · ${copied}`;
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
