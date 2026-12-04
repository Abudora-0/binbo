import { useCallback, useEffect, useState } from "react";
import { accountStorage, type Account, type Storage } from "./api/rclone";
import { formatSize, plural } from "./format";

export type StorageState = Storage | "loading" | "error";
export type StorageMap = Record<number, StorageState>;

export function useStorage(accounts: Account[], ready: boolean) {
  const [storage, setStorage] = useState<StorageMap>({});
  /** Why a drive did not answer, for the ones that did not. */
  const [problems, setProblems] = useState<Record<number, string>>({});

  const refresh = useCallback((id: number) => {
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

  const ids = accounts.map((account) => account.id).join(",");
  useEffect(() => {
    if (ready && ids) ids.split(",").forEach((id) => refresh(Number(id)));
  }, [ids, ready, refresh]);

  return { storage, problems, refresh };
}

export function freeText(state: StorageState | undefined): string {
  if (state === undefined || state === "loading") return "Checking…";
  if (state === "error") return "Space unknown";
  return state.free === null ? "No limit" : `${formatSize(state.free)} free`;
}

export function usedPercent(state: StorageState | undefined): number {
  if (typeof state !== "object" || !state.total) return 0;
  return Math.min(100, ((state.total - (state.free ?? 0)) / state.total) * 100);
}

/** "3 drives · 20.1 GB free in total", counting only drives that report a figure. */
export function totalText(accounts: Account[], storage: StorageMap): string {
  const free = accounts
    .map((account) => storage[account.id])
    .flatMap((state) => (typeof state === "object" && state.free !== null ? [state.free] : []));
  const drives = plural(accounts.length, "drive");
  if (free.length === 0) return drives;
  return `${drives} · ${formatSize(free.reduce((sum, value) => sum + value, 0))} free in total`;
}
