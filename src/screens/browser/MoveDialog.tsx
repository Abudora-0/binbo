import { useState } from "react";
import type { Item } from "../../api/rclone";
import { Dialog } from "../../components/Dialog";
import { FileIcon } from "../../components/FileIcon";
import { joinPath, parentPath, sortEntries } from "../../files";
import { useFolder } from "./useFolder";

interface Props {
  accountId: number;
  driveName: string;
  item: Item;
  onMove: (destination: string) => Promise<unknown>;
  onClose: () => void;
}

export function MoveDialog({ accountId, driveName, item, onMove, onClose }: Props) {
  const [path, setPath] = useState(item.parent);
  const { entries, error } = useFolder(accountId, path, 0);
  const moving = joinPath(item.parent, item.name);
  const folders = sortEntries(entries ?? []).filter(
    (entry) => entry.isDir && !(item.isDir && joinPath(path, entry.name) === moving),
  );

  return (
    <Dialog
      title={`Move ${item.name}`}
      submitLabel="Move here"
      canSubmit={path !== item.parent && entries !== null}
      onSubmit={() => onMove(path)}
      onClose={onClose}
    >
      <p className="muted">
        To: <strong className="strong">{[driveName, ...path.split("/").filter(Boolean)].join(" / ")}</strong>
      </p>
      <div className="folder-picker">
        {path && (
          <button type="button" onClick={() => setPath(parentPath(path))}>Up one level</button>
        )}
        {error && <p className="error" role="alert">{error}</p>}
        {!entries && !error && <p className="muted" role="status">Loading…</p>}
        {entries && folders.length === 0 && <p className="muted">No folders here.</p>}
        {folders.map((folder, index) => (
          <button key={folder.id ?? index} type="button" onClick={() => setPath(joinPath(path, folder.name))}>
            <FileIcon kind="folder" />
            <span>{folder.name}</span>
          </button>
        ))}
      </div>
    </Dialog>
  );
}
