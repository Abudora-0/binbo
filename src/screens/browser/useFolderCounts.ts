import { useEffect, useState } from "react";
import { listFolder, type Entry } from "../../api/rclone";
import { joinPath } from "../../files";

// Each count is one Drive request, so only a few run at once to stay clear of rate limits.
const PARALLEL = 3;

/** Item counts for the folders in a listing, filled in as they arrive. */
export function useFolderCounts(accountId: number, path: string, entries: Entry[] | null) {
  const [counts, setCounts] = useState<Record<string, number>>({});

  useEffect(() => {
    let live = true;
    const queue = (entries ?? []).filter((entry) => entry.isDir).map((entry) => joinPath(path, entry.name));

    async function work() {
      for (let next = queue.shift(); live && next !== undefined; next = queue.shift()) {
        try {
          const children = await listFolder(accountId, next);
          if (live) setCounts((current) => ({ ...current, [`${accountId}:${next}`]: children.length }));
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

  return (name: string): number | undefined => counts[`${accountId}:${joinPath(path, name)}`];
}
