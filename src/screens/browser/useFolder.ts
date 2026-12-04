import { useEffect, useState } from "react";
import { listFolder, type Entry } from "../../api/rclone";

interface Folder {
  /** Null until the first answer for this folder arrives. */
  entries: Entry[] | null;
  error: string | null;
  loading: boolean;
}

/** Lists one folder. Bumping `revision` reloads it while keeping the old rows on screen. */
export function useFolder(accountId: number, path: string, revision: number): Folder {
  const key = `${accountId}:${path}`;
  const [result, setResult] = useState<Folder & { key: string }>({ key, entries: null, error: null, loading: true });

  useEffect(() => {
    let live = true;
    setResult((previous) => ({
      key,
      entries: previous.key === key ? previous.entries : null,
      error: null,
      loading: true,
    }));
    listFolder(accountId, path).then(
      (entries) => live && setResult({ key, entries, error: null, loading: false }),
      (reason) => live && setResult({ key, entries: null, error: String(reason), loading: false }),
    );
    return () => {
      live = false;
    };
  }, [accountId, path, key, revision]);

  // Never show another folder's rows, not even for one frame.
  return result.key === key ? result : { entries: null, error: null, loading: true };
}
