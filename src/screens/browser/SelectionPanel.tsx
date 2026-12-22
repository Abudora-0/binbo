import type { Account, Entry } from "../../api/rclone";
import { DriveBadge } from "../../components/DriveBadge";
import { Icon } from "../../components/Icon";
import { isNative } from "../../files";
import { formatSize, plural } from "../../format";

interface Props {
  entries: Entry[];
  /** The drives holding any of them. */
  places: Account[];
  onDownload: () => void;
  onMove: () => void;
  onTrash: () => void;
}

/** Stands in for the details of one item while several are picked. */
export function SelectionPanel({ entries, places, onDownload, onMove, onTrash }: Props) {
  const files = entries.filter((entry) => !entry.isDir);
  const folders = entries.length - files.length;
  const native = files.filter(isNative).length;
  const bytes = files.reduce((sum, file) => sum + Math.max(file.size, 0), 0);

  return (
    <aside className="selected" aria-label="Selection">
      <div className="selected-card">
        <div className="selected-top">
          <Icon name="selectAll" size={44} />
          <div className="selected-name">{plural(entries.length, "item")}</div>
        </div>
        <dl>
          <div>
            <dt>{places.length > 1 ? "Drives" : "Drive"}</dt>
            <dd className="places">
              {places.map((place) => (
                <span key={place.id}>
                  <DriveBadge account={place} />
                </span>
              ))}
            </dd>
          </div>
          {folders > 0 && <div><dt>Folders</dt><dd>{folders}</dd></div>}
          {files.length > 0 && <div><dt>Files</dt><dd>{files.length} · {formatSize(bytes)}</dd></div>}
        </dl>
      </div>
      <div className="selected-actions">
        <button className="primary" disabled={native === entries.length} onClick={onDownload}>
          <Icon name="download" />
          Download
        </button>
        {native > 0 && (
          <p className="muted selected-note">
            {plural(native, "Google file")} left out, as {native === 1 ? "it opens" : "they open"} in the browser
          </p>
        )}
        <button onClick={onMove}>
          <Icon name="move" />
          Move to…
        </button>
        <button className="trash" onClick={onTrash}>
          <Icon name="trash" />
          Move to trash
        </button>
      </div>
    </aside>
  );
}
