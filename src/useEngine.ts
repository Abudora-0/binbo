import { useEffect, useState } from "react";
import { engineStatus, onEngineStatus, type EngineStatus } from "./api/rclone";

export function useEngine(): EngineStatus {
  const [status, setStatus] = useState<EngineStatus>({ state: "starting" });

  useEffect(() => {
    let live = true;
    let heardEvent = false;
    const subscription = onEngineStatus((next) => {
      heardEvent = true;
      if (live) setStatus(next);
    });
    // Ask only after subscribing, and never let this older answer replace a newer event.
    subscription.then(async () => {
      const current = await engineStatus();
      if (live && !heardEvent) setStatus(current);
    });
    return () => {
      live = false;
      subscription.then((unlisten) => unlisten());
    };
  }, []);

  return status;
}
