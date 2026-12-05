import { useEffect, useRef, type KeyboardEvent } from "react";
import type { Entry } from "../../api/rclone";
import { EntryIcon } from "../../components/FileIcon";
import { displayName, isNative } from "../../files";
import { formatChanged, formatSize, plural } from "../../format";

interface Props {
  rows: { key: string; entry: Entry }[];
  focused: string | null;
  countOf: (name: string) => number | undefined;
  /** Focus the first row when nothing else holds the focus. */
  takeFocus: boolean;
  onFocus: (key: string) => void;
  /** Double click or Enter. */
  onOpen: (key: string, entry: Entry) => void;
  /** Absent at the top of a drive. */
  onUp?: () => void;
}

export function FileTable({ rows, focused, countOf, takeFocus, onFocus, onOpen, onUp }: Props) {
  const table = useRef<HTMLDivElement>(null);
  const names = () => table.current!.querySelectorAll<HTMLButtonElement>(".file-name");

  useEffect(() => {
    if (takeFocus && document.activeElement === document.body) names()[0]?.focus({ preventScroll: true });
    // Only as the folder first appears.
  }, []);

  function keyDown(event: KeyboardEvent, index: number) {
    const { key, entry } = rows[index]!;
    const next = event.key === "ArrowDown" ? index + 1 : event.key === "ArrowUp" ? index - 1 : null;
    if (next !== null) {
      event.preventDefault();
      if (!rows[next]) return;
      names()[next]!.focus();
      onFocus(rows[next].key);
    } else if (event.key === "Enter") {
      event.preventDefault();
      onFocus(key);
      onOpen(key, entry);
    } else if (event.key === "Backspace" && onUp) {
      event.preventDefault();
      onUp();
    }
  }

  return (
    <div ref={table} role="table" aria-label="Files">
      <div role="row" className="file-row file-head">
        <span />
        <span role="columnheader">Name</span>
        <span role="columnheader" className="file-size">Size</span>
        <span role="columnheader" className="file-changed">Changed</span>
      </div>
      {rows.map(({ key, entry }, index) => (
        <div
          key={key}
          role="row"
          className="file-row"
          aria-selected={key === focused}
          onClick={() => onFocus(key)}
          onDoubleClick={() => onOpen(key, entry)}
        >
          <span className="file-icon">
            <EntryIcon entry={entry} />
          </span>
          <button className="file-name" title={displayName(entry)} onKeyDown={(event) => keyDown(event, index)}>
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
