import { useCallback, useEffect, useRef, useState } from "react";
import { getPreferences, onPreferences, savePreferences, type Preferences } from "./api/rclone";
import { useSubscription } from "./useSubscription";

export function usePreferences() {
  const [preferences, setPreferences] = useState<Preferences | null>(null);
  const [error, setError] = useState<string | null>(null);
  /** Kept ahead of the state, so two quick changes do not undo each other. */
  const latest = useRef<Preferences | null>(null);

  const accept = useCallback((next: Preferences) => {
    latest.current = next;
    setPreferences(next);
  }, []);
  const reload = useCallback(
    () => getPreferences().then(accept, (reason) => setError(String(reason))),
    [accept],
  );

  useEffect(() => {
    void reload();
  }, [reload]);
  // Another window may have changed them.
  useSubscription(onPreferences, accept);

  const change = useCallback(
    async (changes: Partial<Preferences>) => {
      if (!latest.current) return;
      const next = { ...latest.current, ...changes };
      accept(next);
      try {
        await savePreferences(next);
        setError(null);
      } catch (reason) {
        setError(String(reason));
        await reload();
      }
    },
    [accept, reload],
  );

  return { preferences, error, change, reload };
}
