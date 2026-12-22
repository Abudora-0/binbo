import type { Account, Entry } from "../../api/rclone";
import { AccountEmail } from "../../components/AccountEmail";
import { DriveBadge } from "../../components/DriveBadge";
import { EntryIcon } from "../../components/FileIcon";
import { Icon } from "../../components/Icon";
import { displayName, isNative, kindOf, previewType, typeLabel } from "../../files";
import { formatChanged } from "../../format";
import { sizeText } from "./FileTable";

export type Action = "open" | "preview" | "download" | "browser" | "rename" | "move" | "trash";

interface Props {
  /** The drives holding the item. Several only for a folder of a combined drive. */
  places: Account[];
  entry: Entry | null;
  /** The folder holding it, from the top of the drive. */
  folder: string;
  count: number | undefined;
  /** The local folder of the pair holding this item. */
  syncedWith: string | undefined;
  onAction: (action: Action) => void;
}

export function SelectedPanel({ places, entry, folder, count, syncedWith, onAction }: Props) {
  return (
    <aside className="selected">
      <div className="selected-card">
        {entry ? (
          <>
            <div className="selected-top">
              <EntryIcon entry={entry} size={56} />
              <div className="selected-name">{displayName(entry)}</div>
              <span className={`pill kind-${kindOf(entry)}`}>{typeLabel(entry)}</span>
            </div>
            <dl>
              <div>
                <dt>{places.length > 1 ? "Drives" : "Drive"}</dt>
                <dd className="places">
                  {places.map((place) => (
                    <span key={place.id}>
                      <DriveBadge account={place} />
                      <AccountEmail account={place} wrap />
                    </span>
                  ))}
                </dd>
              </div>
              <div><dt>Folder</dt><dd>{folder ? folder.split("/").join(" / ") : "Top level"}</dd></div>
              <div><dt>Size</dt><dd>{sizeText(entry, count)}</dd></div>
              <div><dt>Changed</dt><dd>{formatChanged(entry.modTime)}</dd></div>
            </dl>
            <SyncState entry={entry} syncedWith={syncedWith} />
          </>
        ) : (
          <div className="selected-none">
            <Icon name="files" size={34} />
            <p className="muted">Pick a file or folder, or tick several</p>
          </div>
        )}
      </div>

      {entry && (
        <div className="selected-actions">
          {entry.isDir && (
            <button className="primary" onClick={() => onAction("open")}>
              <Icon name="open" />
              Open folder
            </button>
          )}
          {previewType(entry) && (
            <button className="primary" onClick={() => onAction("preview")}>
              <Icon name="eye" />
              Preview
            </button>
          )}
          {isNative(entry) ? (
            <button className="primary" disabled={!entry.id} onClick={() => onAction("browser")}>
              <Icon name="external" />
              Open in browser
            </button>
          ) : (
            <button onClick={() => onAction("download")}>
              <Icon name="download" />
              Download
            </button>
          )}
          <div className="selected-pair">
            <button onClick={() => onAction("rename")}>
              <Icon name="rename" />
              Rename
            </button>
            <button onClick={() => onAction("move")}>
              <Icon name="move" />
              Move to…
            </button>
          </div>
          <button className="trash" onClick={() => onAction("trash")}>
            <Icon name="trash" />
            Move to trash
          </button>
        </div>
      )}
    </aside>
  );
}

function SyncState({ entry, syncedWith }: { entry: Entry; syncedWith: string | undefined }) {
  const synced = !isNative(entry) && syncedWith !== undefined;
  return (
    <p className={synced ? "sync-state synced" : "sync-state"}>
      <Icon name="sync" />
      <span>
        {isNative(entry) ? "Skipped by sync" : synced ? `Synced with ${syncedWith}` : "Not synced"}
      </span>
    </p>
  );
}
