import { joinPath, parentPath, sortEntries } from "../files";
import { useFolder } from "../screens/browser/useFolder";
import { FileIcon } from "./FileIcon";

interface Props {
  accountId: number;
  driveName: string;
  path: string;
  /** Folders to leave out, such as the ones being moved. */
  hidden?: string[];
  onPath: (path: string) => void;
}

/** Walks the folders of one drive. */
export function FolderPicker({ accountId, driveName, path, hidden, onPath }: Props) {
  const { entries, missing, error } = useFolder(accountId, path, 0);
  const folders = sortEntries(entries ?? []).filter(
    (entry) => entry.isDir && !hidden?.includes(joinPath(path, entry.name)),
  );

  return (
    <>
      <p className="muted">
        To: <strong className="strong">{[driveName, ...path.split("/").filter(Boolean)].join(" / ")}</strong>
      </p>
      <div className="folder-picker">
        {path && (
          <button type="button" onClick={() => onPath(parentPath(path))}>Up one level</button>
        )}
        {error && <p className="error" role="alert">{error}</p>}
        {!entries && !error && <p className="muted" role="status">Loading…</p>}
        {missing.length > 0 && <p className="muted">Some drives did not answer, so folders may be missing.</p>}
        {entries && folders.length === 0 && <p className="muted">No folders here.</p>}
        {folders.map((folder, index) => (
          <button key={folder.id ?? index} type="button" onClick={() => onPath(joinPath(path, folder.name))}>
            <FileIcon kind="folder" />
            <span>{folder.name}</span>
            {folder.name !== folder.name.trim() && <span className="muted">(space at the start or end)</span>}
          </button>
        ))}
      </div>
    </>
  );
}
