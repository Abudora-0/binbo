import { useEffect, useRef, type KeyboardEvent, type MouseEvent } from "react";
import type { Account, Entry } from "../../api/rclone";
import { DriveMarks } from "../../components/DriveMarks";
import { EntryIcon } from "../../components/FileIcon";
import { displayName, isNative, type Sort, type SortKey } from "../../files";
import { formatChanged, formatSize, plural } from "../../format";
import type { Selection } from "./useSelection";

interface Props {
  rows: { key: string; entry: Entry }[];
  /** How many there are over all pages. */
  total: number;
  selection: Selection;
  countOf: (name: string) => number | undefined;
  /** The parts of a combined drive, so each row can say where it is. */
  parts: Account[] | null;
  /** Null while the rows are in the order the service gave. */
  sort: Sort | null;
  /** What the dates stand for. */
  dates?: string;
  /** Focus the first row when nothing else holds the focus. */
  takeFocus: boolean;
  onSort: (by: SortKey) => void;
  /** Double click or Enter. */
  onOpen: (key: string, entry: Entry) => void;
  /** Absent at the top of a drive. */
  onUp?: () => void;
}

export function FileTable(props: Props) {
  const { rows, total, selection, countOf, parts, sort, dates = "Changed", takeFocus, onSort, onOpen, onUp } = props;
  const { picked } = selection;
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
      if (event.shiftKey) selection.extendTo(rows[next].key);
      else selection.only(rows[next].key);
    } else if (event.key === "Enter") {
      event.preventDefault();
      selection.only(key);
      onOpen(key, entry);
    } else if (event.key === "Backspace" && onUp) {
      event.preventDefault();
      onUp();
    }
  }

  function click(event: MouseEvent, key: string) {
    if (event.shiftKey) selection.extendTo(key);
    else if (event.ctrlKey || event.metaKey) selection.toggle(key);
    else selection.only(key);
  }

  const heading = (by: SortKey, label: string, className?: string) => {
    const active = sort?.by === by;
    return (
      <span
        role="columnheader"
        className={className}
        aria-sort={active ? (sort.descending ? "descending" : "ascending") : undefined}
      >
        <button type="button" onClick={() => onSort(by)}>
          {label}
          {active && <span aria-hidden="true">{sort.descending ? "↓" : "↑"}</span>}
        </button>
      </span>
    );
  };

  return (
    <div ref={table} role="table" aria-label="Files" className={parts ? "with-drives" : undefined}>
      <div role="row" className="file-row file-head">
        <Check
          label="Select all"
          checked={picked.size === total}
          some={picked.size > 0}
          onToggle={picked.size === total ? selection.clear : selection.all}
        />
        <span />
        {heading("name", "Name")}
        {parts && <span role="columnheader" className="file-drive">Kept in</span>}
        {heading("size", "Size", "file-size")}
        {heading("changed", dates, "file-changed")}
      </div>
      {rows.map(({ key, entry }, index) => (
        <div
          key={key}
          role="row"
          className="file-row"
          aria-selected={picked.has(key)}
          onClick={(event) => click(event, key)}
          onDoubleClick={(event) => !event.shiftKey && !event.ctrlKey && onOpen(key, entry)}
        >
          <Check
            label={`Select ${displayName(entry)}`}
            checked={picked.has(key)}
            onToggle={(range) => (range ? selection.extendTo(key, true) : selection.toggle(key))}
          />
          <span className="file-icon">
            <EntryIcon entry={entry} />
          </span>
          <button className="file-name" title={displayName(entry)} onKeyDown={(event) => keyDown(event, index)}>
            {displayName(entry)}
          </button>
          {parts && (
            <span role="cell" className="file-drive">
              <DriveMarks drives={parts.filter((part) => entry.drives.includes(part.id))} />
            </span>
          )}
          <span role="cell" className="file-size">{sizeText(entry, countOf(entry.name))}</span>
          <span role="cell" className="file-changed">{formatChanged(entry.modTime)}</span>
        </div>
      ))}
    </div>
  );
}

interface CheckProps {
  label: string;
  checked: boolean;
  /** Some of what it stands for is picked, though not all. */
  some?: boolean;
  /** `range` while Shift is held. */
  onToggle: (range: boolean) => void;
}

/** Keeps its clicks from the row, which would pick that row alone. */
function Check({ label, checked, some = false, onToggle }: CheckProps) {
  return (
    <label
      className="file-check"
      title={label}
      onClick={(event) => event.stopPropagation()}
      onDoubleClick={(event) => event.stopPropagation()}
    >
      <input
        ref={(input) => {
          if (input) input.indeterminate = some && !checked;
        }}
        type="checkbox"
        aria-label={label}
        checked={checked}
        onChange={(event) => onToggle((event.nativeEvent as globalThis.MouseEvent).shiftKey)}
      />
    </label>
  );
}

export function sizeText(entry: Entry, count: number | undefined) {
  if (entry.isDir) return count === undefined ? "Folder" : plural(count, "item");
  return isNative(entry) ? "Opens in browser" : formatSize(entry.size);
}
