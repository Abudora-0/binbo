import { useCallback, useEffect, useRef, useState } from "react";
import { cancelTransfer, transferProgress, type Progress } from "./api/rclone";

const POLL_MS = 1000;
const LINGER_MS = 4000;

export interface ActiveTransfer {
  job: number;
  accountId: number;
  direction: "upload" | "download";
  name: string;
  progress: Progress | null;
}

type NewTransfer = Omit<ActiveTransfer, "progress">;

/** Uploads and downloads in flight. `onFinished` runs once for each. */
export function useTransfers(onFinished: (transfer: ActiveTransfer) => void) {
  const [transfers, setTransfers] = useState<ActiveTransfer[]>([]);
  const latest = useRef({ transfers, onFinished });
  latest.current = { transfers, onFinished };

  const dismiss = useCallback((job: number) => {
    setTransfers((current) => current.filter((transfer) => transfer.job !== job));
  }, []);

  const add = useCallback((transfer: NewTransfer) => {
    setTransfers((current) => [...current, { ...transfer, progress: null }]);
  }, []);

  const running = transfers.some((transfer) => !transfer.progress?.finished);

  useEffect(() => {
    if (!running) return;
    let busy = false;

    async function poll() {
      // Nothing to draw while hidden. rclone keeps finished jobs until we ask.
      if (busy || document.hidden) return;
      busy = true;
      for (const transfer of latest.current.transfers.filter((t) => !t.progress?.finished)) {
        const progress = await transferProgress(transfer.job).catch(
          (reason): Progress => ({ finished: true, success: false, error: String(reason), bytes: 0, totalBytes: 0 }),
        );
        setTransfers((current) => current.map((t) => (t.job === transfer.job ? { ...t, progress } : t)));
        if (progress.finished) {
          latest.current.onFinished({ ...transfer, progress });
          if (progress.success) setTimeout(() => dismiss(transfer.job), LINGER_MS);
        }
      }
      busy = false;
    }

    const timer = setInterval(poll, POLL_MS);
    return () => clearInterval(timer);
  }, [running, dismiss]);

  const cancel = useCallback(
    async (job: number) => {
      await cancelTransfer(job).catch(() => {});
      dismiss(job);
    },
    [dismiss],
  );

  return { transfers, add, cancel, dismiss };
}

export type Transfers = ReturnType<typeof useTransfers>;
