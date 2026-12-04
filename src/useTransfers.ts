import { useCallback, useEffect, useRef, useState } from "react";
import { cancelTransfer, transferProgress, uploadFile, type Progress } from "./api/rclone";

const POLL_MS = 1000;
const LINGER_MS = 4000;
/** One missed answer says little about a transfer. This many in a row do. */
const POLL_ATTEMPTS = 5;

export interface ActiveTransfer {
  job: number;
  accountId: number;
  direction: "upload" | "download";
  name: string;
  progress: Progress | null;
  /** Something that went wrong while it carries on. */
  note?: string;
}

type NewTransfer = Omit<ActiveTransfer, "progress">;

interface Waiting {
  accountId: number;
  parent: string;
  source: string;
}

const failed = (reason: unknown): Progress => ({
  finished: true,
  success: false,
  error: String(reason),
  bytes: 0,
  totalBytes: 0,
});

/**
 * Uploads and downloads in flight. At most `limit` uploads run at once, the rest
 * wait. `onFinished` runs once for each that was started.
 */
export function useTransfers(limit: number, onFinished: (transfer: ActiveTransfer) => void) {
  const [transfers, setTransfers] = useState<ActiveTransfer[]>([]);
  const [waiting, setWaiting] = useState(0);
  const latest = useRef({ transfers, onFinished, limit });
  latest.current = { transfers, onFinished, limit };

  const queue = useRef<Waiting[]>([]);
  /** Uploads from the queue that are starting or running. */
  const occupied = useRef(0);
  const uploads = useRef(new Set<number>());
  const misses = useRef(new Map<number, number>());
  /** Numbers for uploads rclone never took on, below any job it hands out. */
  const rejected = useRef(0);

  const dismiss = useCallback((job: number) => {
    setTransfers((current) => current.filter((transfer) => transfer.job !== job));
  }, []);

  const add = useCallback((transfer: NewTransfer) => {
    setTransfers((current) => [...current, { ...transfer, progress: null }]);
  }, []);

  const fill = useCallback(() => {
    async function start({ accountId, parent, source }: Waiting) {
      const entry = { accountId, direction: "upload" as const };
      try {
        const { job, name } = await uploadFile(accountId, parent, source);
        uploads.current.add(job);
        add({ ...entry, job, name });
      } catch (reason) {
        const name = source.split(/[\\/]/).at(-1) ?? source;
        const job = --rejected.current;
        setTransfers((current) => [...current, { ...entry, job, name, progress: failed(reason) }]);
        occupied.current--;
        fill();
      }
    }

    while (occupied.current < latest.current.limit && queue.current.length > 0) {
      occupied.current++;
      void start(queue.current.shift()!);
    }
    setWaiting(queue.current.length);
  }, [add]);

  const upload = useCallback(
    (accountId: number, parent: string, sources: string[]) => {
      queue.current.push(...sources.map((source) => ({ accountId, parent, source })));
      fill();
    },
    [fill],
  );

  const cancelWaiting = useCallback(() => {
    queue.current = [];
    setWaiting(0);
  }, []);

  const release = useCallback(
    (job: number) => {
      misses.current.delete(job);
      if (uploads.current.delete(job)) {
        occupied.current--;
        fill();
      }
    },
    [fill],
  );

  const running = transfers.some((transfer) => !transfer.progress?.finished);

  useEffect(() => {
    if (!running) return;
    let busy = false;

    async function poll() {
      // Nothing to draw while hidden, but waiting uploads still need their turn.
      if (busy || (document.hidden && queue.current.length === 0)) return;
      busy = true;
      for (const transfer of latest.current.transfers.filter((t) => !t.progress?.finished)) {
        const progress = await transferProgress(transfer.job).then(
          (progress) => {
            misses.current.delete(transfer.job);
            return progress;
          },
          (reason) => {
            const missed = (misses.current.get(transfer.job) ?? 0) + 1;
            misses.current.set(transfer.job, missed);
            return missed < POLL_ATTEMPTS ? null : failed(reason);
          },
        );
        if (!progress) continue;
        setTransfers((current) => current.map((t) => (t.job === transfer.job ? { ...t, progress } : t)));
        if (progress.finished) {
          release(transfer.job);
          latest.current.onFinished({ ...transfer, progress });
          if (progress.success) setTimeout(() => dismiss(transfer.job), LINGER_MS);
        }
      }
      busy = false;
    }

    const timer = setInterval(poll, POLL_MS);
    return () => clearInterval(timer);
  }, [running, dismiss, release]);

  const cancel = useCallback(
    async (job: number) => {
      try {
        await cancelTransfer(job);
      } catch (reason) {
        const note = `Could not cancel: ${String(reason)}`;
        setTransfers((current) => current.map((t) => (t.job === job ? { ...t, note } : t)));
        return;
      }
      release(job);
      dismiss(job);
    },
    [dismiss, release],
  );

  return { transfers, waiting, add, upload, cancel, cancelWaiting, dismiss };
}

export type Transfers = ReturnType<typeof useTransfers>;
