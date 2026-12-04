// The words the tray popup uses for pairs and for Binbo as a whole.
import type { Account, Pair } from "../../api/rclone";
import { formatChanged, plural } from "../../format";
import { MODE_LABELS, OUTCOMES, percentDone } from "../sync/labels";

export function statusLine(pairs: Pair[], paused: boolean, engineFailed: boolean): string {
  if (engineFailed) return "The sync engine is not running";
  if (paused) return "Paused · nothing will sync until you resume";
  const state = overall(pairs);
  // The same format sorts as text.
  const latest = pairs.map((pair) => pair.lastRunAt ?? "").sort().at(-1);
  if (!latest) return state;
  const when = formatChanged(latest);
  return `${state} · last checked ${when === "Now" ? "just now" : when.replace(/^(Today|Yesterday)$/, (day) => day.toLowerCase())}`;
}

/** The most pressing thing about the pairs. "All in step" only when every one is. */
function overall(pairs: Pair[]): string {
  if (pairs.length === 0) return "Nothing to sync yet";
  const count = (test: (pair: Pair) => boolean) => pairs.filter(test).length;
  const cases: [number, (n: number) => string][] = [
    [count((pair) => !!pair.progress), (n) => `Syncing ${plural(n, "pair")}`],
    [count((pair) => pair.lastStatus === "failed"), (n) => `${plural(n, "pair")} failed`],
    [count(needsReview), (n) => `${plural(n, "pair")} to review`],
    [
      count((pair) => pair.lastStatus === "interrupted" || pair.lastStatus === "cancelled"),
      (n) => `${plural(n, "pair")} not finished`,
    ],
    [count((pair) => !pair.lastStatus), (n) => `${plural(n, "pair")} not synced yet`],
  ];
  const first = cases.find(([n]) => n > 0);
  return first ? first[1](first[0]) : "All in step";
}

/** A scheduled pair does nothing until its first review. */
function needsReview(pair: Pair): boolean {
  return pair.lastStatus === "review" || (pair.schedule !== "manual" && !pair.reviewedAt);
}

export interface PairState {
  label: string;
  tone: "good" | "run" | "warn" | "bad" | "plain";
  /** Set while there is a run to draw a bar for. */
  percent: number | null;
}

export function pairState(pair: Pair, paused: boolean): PairState {
  const { progress } = pair;
  if (progress) {
    const percent = percentDone(progress);
    const stopped = paused || progress.phase === "paused";
    const verb = stopped ? "Paused" : progress.phase === "checking" ? "Checking" : "Syncing";
    const at = percent === null ? "" : stopped ? ` at ${percent}%` : ` ${percent}%`;
    return { label: verb + at, tone: stopped ? "plain" : "run", percent: percent ?? 0 };
  }
  const still = (label: string, tone: PairState["tone"]): PairState => ({ label, tone, percent: null });
  if (paused) return still("Paused", "plain");
  if (needsReview(pair)) return still("Review", "warn");
  if (!pair.lastStatus) return still("Not synced", "plain");
  const outcome = OUTCOMES[pair.lastStatus];
  return still(outcome.label, outcome.tone);
}

/** The last two parts of a path, which are what tell folders apart. */
export function shortPath(path: string): string {
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts.length <= 2 ? path : parts.slice(-2).join("\\");
}

export function whereText(pair: Pair, account: Account | undefined): string {
  return `${account?.displayName ?? "Drive"} · ${MODE_LABELS[pair.mode].toLowerCase()}`;
}
