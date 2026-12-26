import { useEffect, useMemo, useState } from "react";
import { listEverything, type Account, type Entry, type Listing } from "../../api/rclone";
import { PathIcon } from "../../components/FileIcon";
import { FolderIcon } from "../../components/FolderIcon";
import { displayName } from "../../files";
import { formatSize } from "../../format";

const SHOWN = 100;

/** The last drive listed, so typing and coming back do not ask the service again. */
let cache: { key: string; listing: Promise<Listing> } | null = null;

export function everything(accountId: number, revision: number) {
  const key = `${accountId}:${revision}`;
  if (cache?.key !== key) {
    const listing = listEverything(accountId);
    cache = { key, listing };
    // A failure is not worth keeping.
    listing.catch(() => cache?.listing === listing && (cache = null));
  }
  return cache.listing;
}

/** The folder a found item is in, empty at the top of the drive. */
export const folderOf = (entry: Entry) => entry.path.slice(0, Math.max(0, entry.path.length - entry.name.length - 1));

interface Props {
  account: Account;
  accounts: Account[];
  wanted: string;
  revision: number;
  onShow: (entry: Entry) => void;
}

export function SearchResults({ account, accounts, wanted, revision, onShow }: Props) {
  const [listing, setListing] = useState<Listing | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let live = true;
    setListing(null);
    setError(null);
    everything(account.id, revision).then(
      (value) => live && setListing(value),
      (reason) => live && setError(String(reason)),
    );
    return () => {
      live = false;
    };
  }, [account.id, revision]);

  const found = useMemo(() => {
    const words = wanted.trim().toLowerCase();
    return (listing?.entries ?? [])
      .filter((entry) => displayName(entry).toLowerCase().includes(words))
      .sort((a, b) => displayName(a).localeCompare(displayName(b)));
  }, [listing, wanted]);

  if (error) return <p className="error" role="alert">{error}</p>;
  if (!listing) return <p className="muted no-match" role="status">Looking through the whole drive…</p>;

  return (
    <div className="search-results">
      {listing.missing.map(({ accountId, reason }) => (
        <p key={accountId} className="notice" title={reason}>
          {accounts.find((each) => each.id === accountId)?.displayName} did not answer, so its files were not searched.
        </p>
      ))}
      <p className="muted" role="status">
        {found.length === 0 ? "Nothing in this drive has that name." : `${found.length} ${found.length === 1 ? "match" : "matches"} in this drive`}
        {found.length > SHOWN && `, the first ${SHOWN} shown`}
      </p>
      <ul>
        {found.slice(0, SHOWN).map((entry) => (
          <li key={`${entry.drives[0]}:${entry.isDir}:${entry.id ?? entry.path}`}>
            <button onClick={() => onShow(entry)}>
              {entry.isDir ? <FolderIcon slot={account.colorSlot} size={26} /> : <PathIcon path={entry.name} />}
              <span className="search-name">
                <strong>{displayName(entry)}</strong>
                <span className="muted">in /{folderOf(entry)}</span>
              </span>
              <span className="muted">{!entry.isDir && entry.size >= 0 ? formatSize(entry.size) : ""}</span>
            </button>
          </li>
        ))}
      </ul>
    </div>
  );
}
