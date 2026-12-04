import type { UnlistenFn } from "@tauri-apps/api/event";
import { useEffect, useRef } from "react";

/** Listens to a backend event for as long as the component lives. */
export function useSubscription<T extends unknown[]>(
  subscribe: (handle: (...values: T) => void) => Promise<UnlistenFn>,
  handle: (...values: T) => void,
) {
  const latest = useRef(handle);
  latest.current = handle;

  useEffect(() => {
    const subscription = subscribe((...values) => latest.current(...values));
    return () => {
      void subscription.then((unlisten) => unlisten());
    };
  }, [subscribe]);
}
