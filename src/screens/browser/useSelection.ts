import { useMemo, useRef, useState } from "react";

const NONE: ReadonlySet<string> = new Set();

/** The picked rows of a list. A plain click picks one, and the checkboxes add to it. */
export function useSelection(keys: string[]) {
  const [wanted, setWanted] = useState(NONE);
  /** Where a range starts: the row picked last. */
  const anchor = useRef<string | null>(null);

  // A row may have gone since it was picked.
  const picked = useMemo(() => new Set(keys.filter((key) => wanted.has(key))), [keys, wanted]);

  const only = (key: string) => {
    anchor.current = key;
    setWanted(new Set([key]));
  };

  const toggle = (key: string) => {
    anchor.current = key;
    const next = new Set(picked);
    if (!next.delete(key)) next.add(key);
    setWanted(next);
  };

  /** Picks everything from the anchor to `key`, on top of what is picked if `keep`. */
  const extendTo = (key: string, keep = false) => {
    const start = anchor.current === null ? -1 : keys.indexOf(anchor.current);
    if (start < 0) return only(key);
    const end = keys.indexOf(key);
    const range = keys.slice(Math.min(start, end), Math.max(start, end) + 1);
    setWanted(new Set(keep ? [...picked, ...range] : range));
  };

  const all = () => setWanted(new Set(keys));

  const clear = () => {
    anchor.current = null;
    setWanted(NONE);
  };

  return { picked, only, toggle, extendTo, all, clear };
}

export type Selection = ReturnType<typeof useSelection>;
