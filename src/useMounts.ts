import { useCallback, useEffect, useState } from "react";
import { mountStatus, onMountsChanged, type MountStatus } from "./api/rclone";
import { useSubscription } from "./useSubscription";

/** Whether drives can be mounted, and which are. */
export function useMounts(ready: boolean) {
  const [status, setStatus] = useState<MountStatus | null>(null);

  const reload = useCallback(() => mountStatus().then(setStatus, (reason) => console.error(reason)), []);

  useEffect(() => {
    void reload();
  }, [reload, ready]);
  // WinFsp may have been installed while Binbo was in the background.
  useEffect(() => {
    const again = () => void reload();
    window.addEventListener("focus", again);
    return () => window.removeEventListener("focus", again);
  }, [reload]);
  useSubscription(onMountsChanged, () => void reload());

  const of = (accountId: number) => status?.drives.find((drive) => drive.accountId === accountId) ?? null;

  return { status, reload, of };
}

export type Mounts = ReturnType<typeof useMounts>;
