import { useState } from "react";
import type { Account, Action, Change, Mode, PairSettings, Plan } from "../../api/rclone";
import { FileIcon } from "../../components/FileIcon";
import { PathText } from "../../components/PathText";
import { kindOfFile } from "../../files";
import { formatSize, plural } from "../../format";
import { MODE_ARROWS, MODE_LABELS, remoteLabel, trashName } from "./labels";

interface Props {
  account: Account;
  settings: PairSettings;
  plan: Plan;
  error: string | null;
  starting: boolean;
  onStart: (acknowledged: boolean, phrase: string) => void;
  onEdit: () => void;
  onCancel: () => void;
}

const ACTION_LABELS: Record<Action, string> = { add: "Add", update: "Update", trash: "Trash", conflict: "Keep both" };

/** A two-way change, told from the side it is made to. */
const TWO_WAY_DETAILS = {
  add: { drive: "New on this PC · copied to the drive", pc: "New in the drive · copied to this PC" },
  update: {
    drive: "Changed on this PC · the drive copy will be replaced",
    pc: "Changed in the drive · the copy on this PC will be replaced",
  },
  trash: {
    drive: "Removed on this PC · goes to the Drive trash",
    pc: "Removed in the drive · goes to the Recycle Bin",
  },
};

function detail({ action, side }: Change, mode: Mode, firstSync: boolean): string {
  if (action === "conflict") {
    return firstSync
      ? "Different on each side · both are kept, and the one from this PC is renamed"
      : "Changed on both sides · both are kept, and the older one is renamed";
  }
  if (side) return TWO_WAY_DETAILS[action][side];
  const up = mode === "one_way_up";
  if (action === "add") return up ? "New on this PC" : "New in the drive";
  if (action === "update") return up ? "Changed · the drive copy will be replaced" : "Changed · the copy on this PC will be replaced";
  return `Missing ${up ? "on this PC" : "in the drive"} · goes to ${trashName(mode)}`;
}

export function Review({ account, settings, plan, error, starting, onStart, onEdit, onCancel }: Props) {
  const [filter, setFilter] = useState<Action | "all">("all");
  const [acknowledged, setAcknowledged] = useState(false);
  const [phrase, setPhrase] = useState("");

  const { mode } = settings;
  const up = mode === "one_way_up";
  const twoWay = mode === "two_way";
  const removals = plan.trash.files;
  const conflicts = plan.conflict.files;
  const changes = plan.add.files + plan.update.files + conflicts + removals;
  const wanted = `DELETE ${removals}`;
  const confirmed =
    plan.confirm === "nothing" ||
    (plan.confirm === "acknowledge" && acknowledged) ||
    (plan.confirm === "phrase" && phrase.trim().toUpperCase() === wanted);

  const shown = plan.changes.filter((change) => filter === "all" || change.action === filter);
  const matching = filter === "all" ? changes : plan[filter].files;
  const filters: [Action | "all", string, number][] = [
    ["all", "All", changes],
    ["add", "Add", plan.add.files],
    ["update", "Update", plan.update.files],
    ["trash", "Trash", removals],
  ];
  if (conflicts > 0) filters.push(["conflict", ACTION_LABELS.conflict, conflicts]);

  let startLabel = changes === 0 ? "Done" : `Sync ${plural(changes, "change")}`;
  // The first two-way sync has to run for Binbo to know both sides.
  if (changes === 0 && plan.twoWayFirst) startLabel = "Start syncing";

  return (
    <div className="review">
      <div className="screen-title">
        <span className="muted crumb-line">
          <button className="link" onClick={onCancel}>Sync pairs</button> / {settings.localPath} / <strong>Review</strong>
        </span>
        <span className="eyebrow">Dry run · nothing has changed yet</span>
        <h1>Review before syncing</h1>
      </div>

      <section className="panel strip" aria-label="Pair">
        <div className="pair-end">
          <span className="muted">This PC</span>
          <strong><PathText path={settings.localPath} /></strong>
        </div>
        <span className="pair-direction">
          <span className="pill">{MODE_LABELS[mode]}</span>
          <span aria-hidden="true">{MODE_ARROWS[mode]}</span>
        </span>
        <div className="pair-end">
          <span className="muted">{account.displayName} · Google Drive</span>
          <strong><PathText path={remoteLabel(settings.remotePath)} /></strong>
        </div>
        {!twoWay && (
          <span className="muted">{plural(plan.destinationFiles, "file")} {up ? "in the drive folder" : "in the folder on this PC"}</span>
        )}
      </section>

      {plan.twoWayFirst && (
        <p className="muted">
          Binbo is comparing these folders from scratch, so this sync removes nothing: whatever one side is missing is
          copied to it.
        </p>
      )}

      <section className="tiles" aria-label="Summary">
        <Tile tone="add" label="To add" totals={plan.add} />
        <Tile tone="update" label="To update" totals={plan.update} />
        {conflicts > 0 && <Tile tone="conflict" label="Changed on both sides" totals={plan.conflict} />}
        <Tile tone="trash" label={`To move to ${trashName(mode)}`} totals={plan.trash} alarm={plan.confirm === "phrase"} />
      </section>

      {plan.confirm === "phrase" && twoWay && (
        <section className="notice block" role="alert">
          <strong>Sync paused by the safety check</strong>
          <p>
            This sync would remove {plural(removals, "file")} from a pair of {plural(plan.destinationFiles, "file")},
            above the {plan.limitPercent}% limit. This usually means a folder was moved or emptied. Check{" "}
            <strong><PathText path={settings.localPath} /></strong> and{" "}
            <strong><PathText path={remoteLabel(settings.remotePath)} /></strong> in the drive before you go on.
          </p>
        </section>
      )}
      {plan.confirm === "phrase" && !twoWay && (
        <section className="notice block" role="alert">
          <strong>Sync paused by the safety check</strong>
          <p>
            {removals} of {plan.destinationFiles} files in this pair would be removed from {up ? "the drive" : "this PC"}.
            That is {Math.round((removals / plan.destinationFiles) * 100)}%, above the {plan.limitPercent}% limit. This
            usually means the {up ? "local folder moved, was emptied, or is on a drive that is not connected" : "drive folder was moved or emptied"}.
            Check <strong><PathText path={up ? settings.localPath : remoteLabel(settings.remotePath)} /></strong> before you
            go on.
          </p>
        </section>
      )}
      {plan.sharedNames > 0 && (
        <p className="notice">
          {plural(plan.sharedNames, "item")} {plan.sharedNames === 1 ? "has" : "have"} the same name as another in the same
          folder. Only one of each is synced.
        </p>
      )}

      <section className="panel changes" aria-label="Changes">
        <div className="split">
          <h2>What will change</h2>
          <div className="chips" role="group" aria-label="Filter changes">
            {filters.map(([value, label, count]) => (
              <button key={value} className="chip" aria-pressed={filter === value} onClick={() => setFilter(value)}>
                {label} {count}
              </button>
            ))}
          </div>
        </div>
        {shown.length === 0 && (
          <p className="muted change-empty">{changes === 0 ? "Both folders are already in step." : "Nothing of this kind."}</p>
        )}
        <ul>
          {shown.map((change) => (
            <li key={`${change.action}:${change.side}:${change.path}`} className="change">
              <FileIcon kind={kindOfFile(change.path)} />
              <div>
                <div className="change-name" title={change.path}>{change.path}</div>
                <div className="muted">{detail(change, mode, plan.twoWayFirst)}</div>
              </div>
              <span className={`pill action-${change.action}`}>{ACTION_LABELS[change.action]}</span>
              <span className="muted change-size">{formatSize(change.size)}</span>
            </li>
          ))}
        </ul>
        <p className="muted file-foot">
          Showing {shown.length} of {plural(matching, "change")}
          {plan.googleSkipped > 0 && ` · ${plural(plan.googleSkipped, "Google-native file")} skipped`}
        </p>
      </section>

      <section className="panel confirm" aria-label="Confirm">
        <div className="confirm-text">
          {plan.confirm === "acknowledge" && (
            <label className="check">
              <input type="checkbox" checked={acknowledged} onChange={(e) => setAcknowledged(e.target.checked)} />
              <span>
                I understand {plural(removals, "file")} will move to the{" "}
                {twoWay ? "Drive trash or the Recycle Bin, depending on the side" : trashName(mode)}.{" "}
                {up ? "I can restore them from there for 30 days." : "I can restore them from there."}
              </span>
            </label>
          )}
          {plan.confirm === "phrase" && (
            <label className="field">
              <span>
                To go ahead anyway, type <strong className="phrase">{wanted}</strong> to confirm.
              </span>
              <input
                className="phrase"
                value={phrase}
                onChange={(e) => setPhrase(e.target.value)}
                autoComplete="off"
                spellCheck={false}
              />
            </label>
          )}
          {plan.confirm === "nothing" && <p className="muted">Nothing will be removed.</p>}
          {error && <p className="error" role="alert">{error}</p>}
        </div>
        <div className="toolbar">
          <button onClick={onCancel}>Cancel</button>
          <button onClick={onEdit}>Back to pair settings</button>
          <button className="primary" disabled={!confirmed || starting} onClick={() => onStart(acknowledged, phrase)}>
            {startLabel}
          </button>
        </div>
      </section>
    </div>
  );
}

function Tile({ tone, label, totals, alarm }: { tone: Action; label: string; totals: Plan["add"]; alarm?: boolean }) {
  return (
    <div className={`tile tile-${tone}${alarm ? " alarm" : ""}`}>
      <div className="eyebrow">{label}</div>
      <div className="tile-figure">
        <span>{totals.files}</span>
        <span className="muted">{totals.files === 1 ? "file" : "files"} · {formatSize(totals.bytes)}</span>
      </div>
    </div>
  );
}
