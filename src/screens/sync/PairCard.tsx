import { useEffect, useState } from "react";
import { cancelSync, pairHistory, type Account, type Pair, type SyncJob } from "../../api/rclone";
import { driveStyle } from "../../components/driveStyle";
import { FolderIcon } from "../../components/FolderIcon";
import { PathText } from "../../components/PathText";
import { formatWhen } from "../../format";
import {
  jobText,
  lastRunText,
  MODE_ARROWS,
  MODE_LABELS,
  OUTCOMES,
  percentDone,
  progressText,
  remoteLabel,
} from "./labels";

interface Props {
  pair: Pair;
  account: Account;
  ready: boolean;
  paused: boolean;
  onSync: () => void;
  onPreview: () => void;
  onEdit: () => void;
  onRemove: () => void;
}

export function PairCard({ pair, account, ready, paused, onSync, onPreview, onEdit, onRemove }: Props) {
  const status = pair.progress ? "running" : pair.lastStatus;
  const troubled = status === "failed" || status === "review" || status === "interrupted";
  const [toggled, setToggled] = useState<boolean | null>(null);
  const showHistory = toggled ?? troubled;
  const { progress } = pair;
  const outcome =
    progress?.phase === "paused"
      ? { label: "Paused", tone: "plain" as const }
      : status
        ? OUTCOMES[status]
        : { label: "Not synced yet", tone: "plain" as const };
  const done = (progress && percentDone(progress)) ?? 0;

  return (
    <li className="pair-card" style={driveStyle(account.colorSlot)}>
      <div className="pair-route">
        <div className="pair-end">
          <span className="muted">This PC</span>
          <strong><PathText path={pair.localPath} /></strong>
        </div>
        <span className="pair-direction">
          <span className="pill">{MODE_LABELS[pair.mode]}</span>
          <span aria-hidden="true">{MODE_ARROWS[pair.mode]}</span>
        </span>
        <div className="pair-end">
          <span className="muted pair-drive">
            <FolderIcon slot={account.colorSlot} size={16} />
            {account.displayName}
          </span>
          <strong><PathText path={remoteLabel(pair.remotePath)} /></strong>
        </div>
      </div>

      <div className="split">
        <div className="pair-status">
          <span className={`pill tone-${outcome.tone}`}>{outcome.label}</span>
          <span className="muted" role="status">
            {progress ? progressText(progress, pair.mode) : lastRunText(pair)}
          </span>
        </div>
        <div className="toolbar">
          {progress ? (
            <button onClick={() => void cancelSync(pair.id)}>Cancel sync</button>
          ) : (
            <>
              <button className="primary" onClick={onSync} disabled={!ready || paused}>Sync now</button>
              <button onClick={onPreview} disabled={!ready}>Preview</button>
              <button onClick={onEdit}>Edit</button>
              <button onClick={onRemove}>Remove</button>
            </>
          )}
          <button className="link" aria-expanded={showHistory} onClick={() => setToggled(!showHistory)}>
            History
          </button>
        </div>
      </div>

      {progress && (
        <span className="meter">
          <span style={{ width: `${done}%` }} />
        </span>
      )}
      {showHistory && <History pair={pair} />}
    </li>
  );
}

function History({ pair }: { pair: Pair }) {
  const [jobs, setJobs] = useState<SyncJob[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    pairHistory(pair.id).then(setJobs, (reason) => setError(String(reason)));
  }, [pair.id, pair.lastStatus, pair.lastRunAt]);

  if (error) return <p className="error" role="alert">{error}</p>;
  if (!jobs) return <p className="muted" role="status">Loading history…</p>;
  if (jobs.length === 0) return <p className="muted">No runs yet.</p>;

  return (
    <ol className="history">
      {jobs.map((job) => (
        <li key={job.id}>
          <span className="muted">{formatWhen(job.startedAt)}</span>
          <strong>{OUTCOMES[job.status].label}</strong>
          <span>{jobText(job, pair.mode)}</span>
          {job.errorSummary && <span className="error">{job.errorSummary}</span>}
          {job.status === "interrupted" && (
            <span className="muted">Binbo closed during this run. Sync again to finish it.</span>
          )}
        </li>
      ))}
    </ol>
  );
}
