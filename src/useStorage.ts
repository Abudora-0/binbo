import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { accountStorage, type Account, type Storage } from "./api/rclone";
import { holdersOf, isCombined, topLevel } from "./drives";
import { formatSize, plural } from "./format";

export type StorageState = Storage | "loading" | "error";
export type StorageMap = Record<number, StorageState>;

export function useStorage(accounts: Account[], ready: boolean) {
  const [known, setStorage] = useState<StorageMap>({});
  /** Why a drive did not answer, for the ones that did not. */
  const [problems, setProblems] = useState<Record<number, string>>({});

  const ask = useCallback((id: number) => {
    setStorage((current) => ({ ...current, [id]: current[id] ?? "loading" }));
    accountStorage(id).then(
      (value) => {
        setStorage((current) => ({ ...current, [id]: value }));
        setProblems(({ [id]: _, ...rest }) => rest);
      },
      (reason) => {
        setStorage((current) => ({ ...current, [id]: "error" }));
        setProblems((current) => ({ ...current, [id]: String(reason) }));
      },
    );
  }, []);

  const latest = useRef(accounts);
  latest.current = accounts;
  const refresh = useCallback(
    (id: number) => {
      const account = latest.current.find((each) => each.id === id);
      if (account) holdersOf(account, latest.current).forEach((holder) => ask(holder.id));
      else ask(id);
    },
    [ask],
  );

  // A combined drive is the sum of its parts, so only the parts are asked.
  const ids = accounts.filter((account) => !isCombined(account)).map((account) => account.id).join(",");
  useEffect(() => {
    if (ready && ids) ids.split(",").forEach((id) => ask(Number(id)));
  }, [ids, ready, ask]);

  const storage = useMemo(() => {
    const combined = accounts.filter(isCombined);
    if (combined.length === 0) return known;
    const sums = combined.map((account) => [account.id, sum(account.members.map((id) => known[id]))]);
    return { ...known, ...Object.fromEntries(sums) } as StorageMap;
  }, [accounts, known]);

  return { storage, problems, refresh };
}

/** Leaves out parts that do not answer, unless none does. */
function sum(parts: (StorageState | undefined)[]): StorageState {
  const answered = parts.filter((part) => typeof part === "object");
  if (parts.some((part) => part === undefined || part === "loading")) return "loading";
  if (answered.length === 0) return "error";
  const add = (field: keyof Storage) =>
    answered.reduce<number | null>((total, part) => {
      const value = part[field];
      return total === null || value === null ? null : total + value;
    }, 0);
  return { total: add("total"), used: add("used"), free: add("free") };
}

export function freeText(state: StorageState | undefined): string {
  if (state === undefined || state === "loading") return "Checking…";
  if (state === "error") return "Space unknown";
  if (state.free !== null) return `${formatSize(state.free)} free`;
  // Backblaze reports nothing at all, unlike an account without a limit.
  return state.used === null ? "Space not shown" : "No limit";
}

export function usedPercent(state: StorageState | undefined): number {
  if (typeof state !== "object" || !state.total) return 0;
  return Math.min(100, ((state.total - (state.free ?? 0)) / state.total) * 100);
}

/** "3 drives · 20.1 GB free in total", counting only drives that report a figure. */
export function totalText(accounts: Account[], storage: StorageMap): string {
  const free = topLevel(accounts)
    .map((account) => storage[account.id])
    .flatMap((state) => (typeof state === "object" && state.free !== null ? [state.free] : []));
  const drives = plural(accounts.filter((account) => !isCombined(account)).length, "drive");
  if (free.length === 0) return drives;
  return `${drives} · ${formatSize(free.reduce((sum, value) => sum + value, 0))} free in total`;
}
