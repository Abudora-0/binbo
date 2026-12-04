import { useCallback, useEffect, useRef, useState } from "react";
import { listPairs, onSyncChanged, type Pair } from "./api/rclone";
import { useSubscription } from "./useSubscription";

const POLL_MS = 1000;

/** The folder pairs, refreshed while any of them is syncing. */
export function usePairs(onFinished: (accountId: number) => void) {
  const [pairs, setPairs] = useState<Pair[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const syncing = useRef(new Set<number>());
  const finished = useRef(onFinished);
  finished.current = onFinished;

  const reload = useCallback(
    () =>
      listPairs().then(
        (next) => {
          for (const pair of next) {
            if (syncing.current.has(pair.id) && !pair.progress) finished.current(pair.accountId);
          }
          syncing.current = new Set(next.filter((pair) => pair.progress).map((pair) => pair.id));
          setPairs(next);
          setError(null);
        },
        (reason) => setError(String(reason)),
      ),
    [],
  );

  useEffect(() => {
    void reload();
  }, [reload]);
  useSubscription(onSyncChanged, () => void reload());

  const running = pairs?.some((pair) => pair.progress) ?? false;
  useEffect(() => {
    if (!running) return;
    // Nothing to draw while hidden. The run carries on in the backend.
    const timer = setInterval(() => !document.hidden && void reload(), POLL_MS);
    return () => clearInterval(timer);
  }, [running, reload]);

  return { pairs, error, reload };
}
