import { useCallback, useEffect, useState } from "react";
import { desktopStatus, onSyncChanged, type DesktopStatus } from "./api/rclone";
import { useSubscription } from "./useSubscription";

/** Whether syncing is paused, and what the desktop around Binbo offers. */
export function useDesktop() {
  const [status, setStatus] = useState<DesktopStatus>({ paused: false, shortcut: false });

  const reload = useCallback(
    () => desktopStatus().then(setStatus, (reason) => console.error(reason)),
    [],
  );

  useEffect(() => {
    void reload();
  }, [reload]);
  useSubscription(onSyncChanged, () => void reload());

  return { ...status, reload };
}
