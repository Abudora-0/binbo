import { useCallback, useEffect, useMemo, useState } from "react";
import { listFolder, type Account, type Entry, type Listing } from "../api/rclone";
import { driveStyle } from "../components/driveStyle";
import { FileIcon } from "../components/FileIcon";
import { displayName, extensionOf, isNative, kindOf, sortEntries } from "../files";
import { formatChanged, formatSize } from "../format";

export interface Place {
  accountId: number;
  path: string;
}

interface Props {
  account: Account;
  path: string;
  onOpen: (path: string) => void;
  onBack: () => void;
}

export function Folder({ account, path, onOpen, onBack }: Props) {
  const [listing, setListing] = useState<Listing | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(() => {
    setError(null);
    listFolder(account.id, path).then(setListing, (reason) => setError(String(reason)));
  }, [account.id, path]);
  useEffect(load, [load]);

  const entries = useMemo(() => sortEntries(listing?.entries ?? [], { by: "name", descending: false }), [listing]);
  const title = path.split("/").pop() || account.displayName;

  return (
    <section className="phone-folder" style={driveStyle(account.colorSlot)}>
      <button className="phone-back" onClick={onBack}>
        ‹ {path ? account.displayName : "Drives"}
      </button>
      <h1>{title}</h1>
      <div className="accent-bar" />
      {error && (
        <div className="notice" role="alert">
          <span>{error}</span>
          <button onClick={load}>Try again</button>
        </div>
      )}
      {!listing && !error && <p className="muted" role="status">Loading…</p>}
      {listing?.entries.length === 0 && <p className="muted">This folder is empty.</p>}
      <ul className="phone-list">
        {entries.map((entry) => (
          <li key={`${entry.isDir}:${entry.id ?? entry.name}`}>
            {entry.isDir ? (
              <button onClick={() => onOpen(path ? `${path}/${entry.name}` : entry.name)}>
                <Row entry={entry} />
              </button>
            ) : (
              <div>
                <Row entry={entry} />
              </div>
            )}
          </li>
        ))}
      </ul>
    </section>
  );
}

function Row({ entry }: { entry: Entry }) {
  const size = entry.isDir || isNative(entry) ? null : formatSize(entry.size);
  const details = [size, formatChanged(entry.modTime)].filter(Boolean).join(" · ");
  return (
    <>
      <FileIcon kind={kindOf(entry)} extension={extensionOf(entry.name)} hollow={isNative(entry)} />
      <span className="phone-row-text">
        <span>{displayName(entry)}</span>
        <span className="muted">{details}</span>
      </span>
    </>
  );
}
