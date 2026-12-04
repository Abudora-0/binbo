import type { Entry } from "../../api/rclone";
import { FileIcon } from "../../components/FileIcon";
import { displayName, isNative, kindOf } from "../../files";
import { formatChanged, formatSize, plural } from "../../format";

interface Props {
  rows: { key: string; entry: Entry }[];
  focused: string | null;
  checked: Set<string>;
  countOf: (name: string) => number | undefined;
  onFocus: (key: string) => void;
  onCheck: (key: string) => void;
  onOpen: (entry: Entry) => void;
}

export function FileTable({ rows, focused, checked, countOf, onFocus, onCheck, onOpen }: Props) {
  return (
    <div role="table" aria-label="Files">
      <div role="row" className="file-row file-head">
        <span />
        <span />
        <span role="columnheader">Name</span>
        <span role="columnheader" className="file-size">Size</span>
        <span role="columnheader" className="file-changed">Changed</span>
      </div>
      {rows.map(({ key, entry }) => (
        <div
          key={key}
          role="row"
          className="file-row"
          aria-selected={key === focused}
          onClick={() => onFocus(key)}
          onDoubleClick={() => onOpen(entry)}
        >
          <input
            type="checkbox"
            checked={checked.has(key)}
            onChange={() => onCheck(key)}
            onDoubleClick={(event) => event.stopPropagation()}
            aria-label={`Select ${displayName(entry)}`}
          />
          <span className="file-icon">
            <FileIcon kind={kindOf(entry)} />
          </span>
          <button
            className="file-name"
            title={displayName(entry)}
            onKeyDown={(event) => {
              if (event.key === "Enter" && entry.isDir) {
                event.preventDefault();
                onOpen(entry);
              }
            }}
          >
            {displayName(entry)}
          </button>
          <span role="cell" className="file-size">{sizeText(entry, countOf(entry.name))}</span>
          <span role="cell" className="file-changed">{formatChanged(entry.modTime)}</span>
        </div>
      ))}
    </div>
  );
}

export function sizeText(entry: Entry, count: number | undefined) {
  if (entry.isDir) return count === undefined ? "Folder" : plural(count, "item");
  return isNative(entry) ? "Opens in browser" : formatSize(entry.size);
}
