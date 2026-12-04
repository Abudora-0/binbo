import { useEffect, useState } from "react";
import { listFolder, type Account, type Entry } from "../api/rclone";
import { formatDate, formatSize } from "../format";

type Listing = { state: "loading" } | { state: "error"; message: string } | { state: "loaded"; entries: Entry[] };

export function RootListing({ account }: { account: Account }) {
  const [listing, setListing] = useState<Listing>({ state: "loading" });
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    let live = true;
    setListing({ state: "loading" });
    listFolder(account.id).then(
      (entries) => live && setListing({ state: "loaded", entries: sortEntries(entries) }),
      (reason) => live && setListing({ state: "error", message: String(reason) }),
    );
    return () => {
      live = false;
    };
  }, [account.id, attempt]);

  return (
    <section className="panel" style={{ "--bar": `var(--drive-${account.colorSlot})` } as React.CSSProperties}>
      <div className="split">
        <h1>{account.displayName}</h1>
        <button onClick={() => setAttempt((n) => n + 1)} disabled={listing.state === "loading"}>Refresh</button>
      </div>
      <div className="accent-bar" />

      {listing.state === "loading" && <p className="muted" role="status">Loading…</p>}
      {listing.state === "error" && <p className="error" role="alert">{listing.message}</p>}
      {listing.state === "loaded" && (
        <>
          <table className="files">
            <thead>
              <tr>
                <th>Name</th>
                <th className="number">Size</th>
                <th className="number">Changed</th>
              </tr>
            </thead>
            <tbody>
              {listing.entries.map((entry, index) => (
                // Drive allows two files with the same name, so the path alone is not a key.
                <tr key={`${entry.path}:${index}`}>
                  <td title={entry.name}>{entry.name}</td>
                  <td className="number">{entry.isDir ? "Folder" : formatSize(entry.size)}</td>
                  <td className="number">{formatDate(entry.modTime)}</td>
                </tr>
              ))}
            </tbody>
          </table>
          <p className="muted stack">{listing.entries.length} items at the top level</p>
        </>
      )}
    </section>
  );
}

const sortEntries = (entries: Entry[]) =>
  [...entries].sort((a, b) => Number(b.isDir) - Number(a.isDir) || a.name.localeCompare(b.name));
