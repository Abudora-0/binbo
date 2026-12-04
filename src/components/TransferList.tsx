import { formatSize, plural } from "../format";
import type { ActiveTransfer, Transfers } from "../useTransfers";

export function TransferList({ transfers: list }: { transfers: Transfers }) {
  const { transfers, waiting, cancel, cancelWaiting, dismiss } = list;
  if (transfers.length === 0 && waiting === 0) return null;
  return (
    <section className="transfers" aria-label="Transfers">
      {transfers.map((transfer) => {
        const done = transfer.progress?.finished === true;
        const failed = done && !transfer.progress?.success;
        return (
          <div key={transfer.job} className="transfer">
            <div className="transfer-text">
              <strong>{transfer.name}</strong>
              <span className={failed ? "error" : "muted"} role={failed ? "alert" : undefined}>
                {describe(transfer)}
              </span>
              {!done && (
                <span className="meter">
                  <span style={{ width: `${percent(transfer)}%` }} />
                </span>
              )}
            </div>
            <button onClick={() => (done ? dismiss(transfer.job) : cancel(transfer.job))}>
              {done ? "Dismiss" : "Cancel"}
            </button>
          </div>
        );
      })}
      {waiting > 0 && (
        <div className="transfer">
          <div className="transfer-text">
            <span className="muted">{plural(waiting, "more upload")} waiting</span>
          </div>
          <button onClick={cancelWaiting}>Cancel waiting</button>
        </div>
      )}
    </section>
  );
}

function percent({ progress }: ActiveTransfer) {
  return progress?.totalBytes ? Math.min(100, (progress.bytes / progress.totalBytes) * 100) : 0;
}

function describe(transfer: ActiveTransfer) {
  const { direction, progress, note } = transfer;
  const verb = direction === "upload" ? "Upload" : "Download";
  if (progress?.finished) return progress.success ? `${verb} finished` : `${verb} failed: ${progress.error}`;
  if (note) return note;
  if (!progress?.totalBytes) return `${verb} starting…`;
  return `${verb}ing · ${formatSize(progress.bytes)} of ${formatSize(progress.totalBytes)}`;
}
