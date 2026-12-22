import { useEffect, useState } from "react";
import { listFolder, type Entry } from "../../api/rclone";
import { joinPath } from "../../files";

// Each count is a request to the drive, so only a few run at once and an answer is
// reused for a while, to stay clear of rate limits.
const PARALLEL = 3;
const FRESH_MS = 60_000;

const known = new Map<string, { count: number; at: number }>();

/** Call after changing a drive, so its counts are asked for again. */
export function forgetCounts(accountId: number) {
  for (const key of known.keys()) {
    if (key.startsWith(`${accountId}:`)) known.delete(key);
  }
}

/** Item counts for the folders in a listing, filled in as they arrive. */
export function useFolderCounts(accountId: number, path: string, entries: Entry[] | null) {
  const [, setArrived] = useState(0);

  useEffect(() => {
    let live = true;
    const queue = (entries ?? [])
      .filter((entry) => entry.isDir)
      .map((entry) => joinPath(path, entry.name))
      .filter((folder) => Date.now() - (known.get(`${accountId}:${folder}`)?.at ?? 0) > FRESH_MS);

    async function work() {
      for (let next = queue.shift(); live && next !== undefined; next = queue.shift()) {
        try {
          const { entries: children, missing } = await listFolder(accountId, next);
          // Part of a count would only mislead.
          if (missing.length > 0) continue;
          known.set(`${accountId}:${next}`, { count: children.length, at: Date.now() });
          if (live) setArrived((n) => n + 1);
        } catch {
          // A missing count is not worth an error message. The row says "Folder".
        }
      }
    }

    for (let i = 0; i < PARALLEL; i++) void work();
    return () => {
      live = false;
    };
  }, [accountId, path, entries]);

  return (name: string): number | undefined => known.get(`${accountId}:${joinPath(path, name)}`)?.count;
}
