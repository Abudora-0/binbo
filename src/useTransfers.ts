import { useCallback, useEffect, useRef, useState } from "react";
import {
  cancelTransfer,
  downloadInto,
  transferProgress,
  uploadFile,
  type Item,
  type Progress,
  type Transfer,
} from "./api/rclone";

const POLL_MS = 1000;
/** While others wait for a place, as a small file is done long before a second is up. */
const POLL_QUEUED_MS = 250;
const LINGER_MS = 4000;
/** One missed answer says little about a transfer. This many in a row do. */
const POLL_ATTEMPTS = 5;

export interface ActiveTransfer {
  job: number;
  accountId: number;
  direction: "upload" | "download";
  name: string;
  /** The file being uploaded, or the folder being downloaded into. */
  local?: string;
  progress: Progress | null;
  /** Something that went wrong while it carries on. */
  note?: string;
}

type NewTransfer = Omit<ActiveTransfer, "progress">;

interface Waiting {
  accountId: number;
  direction: ActiveTransfer["direction"];
  name: string;
  local: string;
  start: () => Promise<Transfer>;
}

const failed = (reason: unknown): Progress => ({
  finished: true,
  success: false,
  error: String(reason),
  bytes: 0,
  totalBytes: 0,
});

/**
 * Uploads and downloads in flight. At most `limit` from the queue run at once, the
 * rest wait. `onFinished` runs once for each that was started, at once when
 * `whileHidden` asks for that, otherwise when the window is next looked at.
 */
export function useTransfers(limit: number, onFinished: (transfer: ActiveTransfer) => void, whileHidden = false) {
  const [transfers, setTransfers] = useState<ActiveTransfer[]>([]);
  const [waiting, setWaiting] = useState(0);
  const latest = useRef({ transfers, onFinished, limit });
  latest.current = { transfers, onFinished, limit };

  const queue = useRef<Waiting[]>([]);
  /** Those from the queue that are starting or running. */
  const occupied = useRef(0);
  const queued = useRef(new Set<number>());
  const misses = useRef(new Map<number, number>());
  /** Numbers for transfers rclone never took on, below any job it hands out. */
  const rejected = useRef(0);

  const dismiss = useCallback((job: number) => {
    setTransfers((current) => current.filter((transfer) => transfer.job !== job));
  }, []);

  const add = useCallback((transfer: NewTransfer) => {
    setTransfers((current) => [...current, { ...transfer, progress: null }]);
  }, []);

  const fill = useCallback(() => {
    async function run({ start, ...entry }: Waiting) {
      try {
        const { job, name } = await start();
        queued.current.add(job);
        add({ ...entry, job, name });
      } catch (reason) {
        const job = --rejected.current;
        setTransfers((current) => [...current, { ...entry, job, progress: failed(reason) }]);
        occupied.current--;
        fill();
      }
    }

    while (occupied.current < latest.current.limit && queue.current.length > 0) {
      occupied.current++;
      void run(queue.current.shift()!);
    }
    setWaiting(queue.current.length);
  }, [add]);

  const upload = useCallback(
    (accountId: number, parent: string, sources: string[]) => {
      for (const source of sources) {
        const name = source.split(/[\\/]/).at(-1) ?? source;
        const start = () => uploadFile(accountId, parent, source);
        queue.current.push({ accountId, direction: "upload", name, local: source, start });
      }
      fill();
    },
    [fill],
  );

  const download = useCallback(
    (accountId: number, items: Item[], folder: string) => {
      for (const item of items) {
        const start = () => downloadInto(accountId, item, folder);
        queue.current.push({ accountId, direction: "download", name: item.name, local: folder, start });
      }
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
      if (queued.current.delete(job)) {
        occupied.current--;
        fill();
      }
    },
    [fill],
  );

  const running = transfers.some((transfer) => !transfer.progress?.finished);

  useEffect(() => {
    if (!running) return;
    let timer = 0;
    let stopped = false;

    async function check(transfer: ActiveTransfer) {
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
      if (!progress) return;
      setTransfers((current) => current.map((t) => (t.job === transfer.job ? { ...t, progress } : t)));
      if (progress.finished) {
        release(transfer.job);
        latest.current.onFinished({ ...transfer, progress });
        if (progress.success) setTimeout(() => dismiss(transfer.job), LINGER_MS);
      }
    }

    async function poll() {
      // Nothing to draw while hidden, but those waiting still need their turn.
      if (whileHidden || !document.hidden || queue.current.length > 0) {
        await Promise.all(latest.current.transfers.filter((t) => !t.progress?.finished).map(check));
      }
      if (!stopped) schedule();
    }

    function schedule() {
      const hurry = queue.current.length > 0 && misses.current.size === 0;
      timer = window.setTimeout(poll, hurry ? POLL_QUEUED_MS : POLL_MS);
    }

    schedule();
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  }, [running, whileHidden, dismiss, release]);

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

  return { transfers, waiting, add, upload, download, cancel, cancelWaiting, dismiss };
}

export type Transfers = ReturnType<typeof useTransfers>;
