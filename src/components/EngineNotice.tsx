import { useState } from "react";
import { restartEngine, type EngineStatus } from "../api/rclone";

export function EngineNotice({ status }: { status: EngineStatus }) {
  const [dismissed, setDismissed] = useState<string | null>(null);

  switch (status.state) {
    case "ready":
      if (!status.recoveredFrom || status.recoveredFrom === dismissed) return null;
      return (
        <div className="notice" role="alert">
          <span>The sync engine was restarted: {status.recoveredFrom}</span>
          <button onClick={() => setDismissed(status.recoveredFrom)}>Dismiss</button>
        </div>
      );
    case "restarting":
      return (
        <div className="notice" role="alert">
          <span>Restarting the sync engine: {status.reason}</span>
        </div>
      );
    case "failed":
      return (
        <div className="notice" role="alert">
          <span>The sync engine could not start: {status.reason}</span>
          <button onClick={() => restartEngine()}>Try again</button>
        </div>
      );
    case "starting":
      return <p className="muted" role="status">Starting the sync engine…</p>;
    case "stopped":
      return null;
  }
}
