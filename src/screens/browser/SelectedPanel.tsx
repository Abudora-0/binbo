import type { Entry } from "../../api/rclone";
import { displayName, isNative, KIND_LABELS, kindOf } from "../../files";
import { formatChanged } from "../../format";
import { sizeText } from "./FileTable";

export type Action = "open" | "download" | "browser" | "rename" | "move" | "trash";

interface Props {
  entry: Entry | null;
  location: string;
  count: number | undefined;
  /** The local folder of the pair holding this item. */
  syncedWith: string | undefined;
  onAction: (action: Action) => void;
}

export function SelectedPanel({ entry, location, count, syncedWith, onAction }: Props) {
  return (
    <aside className="selected">
      <div className="selected-card">
        <div className="eyebrow">Selected</div>
        {entry ? (
          <>
            <div className="selected-name">{displayName(entry)}</div>
            <span className={`pill kind-${kindOf(entry)}`}>{isNative(entry) ? "Google-native" : KIND_LABELS[kindOf(entry)]}</span>
            <dl>
              <div><dt>Size:</dt><dd>{sizeText(entry, count)}</dd></div>
              <div><dt>Changed:</dt><dd>{formatChanged(entry.modTime)}</dd></div>
              <div><dt>Where:</dt><dd>{location}</dd></div>
              <div>
                <dt>Sync:</dt>
                <dd>{isNative(entry) ? "Google-native · skipped by sync" : syncedWith ? `Synced with ${syncedWith}` : "Not in a synced pair"}</dd>
              </div>
            </dl>
          </>
        ) : (
          <p className="muted">Pick a file or folder to see its details and actions.</p>
        )}
      </div>

      {entry && (
        <div className="selected-actions">
          {entry.isDir && <button onClick={() => onAction("open")}>Open folder</button>}
          <button className="primary" disabled={isNative(entry)} onClick={() => onAction("download")}>Download</button>
          {isNative(entry) && (
            <button disabled={!entry.id} onClick={() => onAction("browser")}>Open in browser</button>
          )}
          <button onClick={() => onAction("rename")}>Rename</button>
          <button onClick={() => onAction("move")}>Move to…</button>
          <button className="trash" onClick={() => onAction("trash")}>Move to Drive trash</button>
        </div>
      )}
      <p className="muted selected-note">
        Deleted files stay in the Drive trash, so you can get them back. Moving files between two accounts comes later.
      </p>
    </aside>
  );
}
