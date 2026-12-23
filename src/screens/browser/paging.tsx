import { useMemo, useState } from "react";
import { Chips } from "../../components/Chips";
import { plural } from "../../format";

const SIZES = [25, 50] as const;
const STORAGE_KEY = "binbo.pageSize";

/** The page each folder was left on, so going back up returns to it. */
const places = new Map<string, number>();

export function usePaging<T>(folder: string, items: T[]) {
  const [size, setSize] = useState(() => (localStorage.getItem(STORAGE_KEY) === "25" ? 25 : 50));
  const [wanted, setWanted] = useState(() => places.get(folder) ?? 0);

  const pages = Math.max(1, Math.ceil(items.length / size));
  // The folder may have shrunk since the page was chosen.
  const page = Math.min(wanted, pages - 1);
  const start = page * size;
  const visible = useMemo(() => items.slice(start, start + size), [items, start, size]);

  const goTo = (next: number) => {
    places.set(folder, next);
    setWanted(next);
  };
  const resize = (next: number) => {
    localStorage.setItem(STORAGE_KEY, String(next));
    setSize(next);
    // The first row on screen stays on screen.
    goTo(Math.floor(start / next));
  };

  return { visible, page, pages, size, start, total: items.length, goTo, resize };
}

export type Paging = Omit<ReturnType<typeof usePaging>, "visible">;

/** Nothing to show while the whole folder fits on the smallest page. */
export function Pager({ paging }: { paging: Paging }) {
  const { page, pages, size, total, goTo, resize } = paging;
  if (total <= SIZES[0]) return null;
  const first = page === 0;
  const last = page === pages - 1;

  return (
    <nav className="pager" aria-label="Pages">
      <div className="pager-steps">
        <button onClick={() => goTo(0)} disabled={first}>First</button>
        <button onClick={() => goTo(page - 1)} disabled={first}>Previous</button>
        <span aria-live="polite">
          Page {page + 1} of {pages}
        </span>
        <button onClick={() => goTo(page + 1)} disabled={last}>Next</button>
        <button onClick={() => goTo(pages - 1)} disabled={last}>Last</button>
      </div>
      <div className="pager-size">
        <span className="muted">Per page</span>
        <Chips label="Items per page" value={size} options={SIZES.map((n) => [n, String(n)])} onChange={resize} />
      </div>
    </nav>
  );
}

export function countText(start: number, shown: number, total: number) {
  return shown === total ? plural(total, "item") : `${start + 1} to ${start + shown} of ${total} items`;
}
