import { useEffect, useMemo, useState } from "react";
import type { Listing } from "../api/rclone";
import { driveStyle } from "../components/driveStyle";
import { displayName } from "../files";
import { everything, folderOf } from "../screens/browser/Search";
import { BackBar } from "./BackBar";
import { FileList, type FileActions } from "./FileList";

const SHOWN = 100;

interface Props extends FileActions {
  wanted: string;
  revision: number;
  onWanted: (wanted: string) => void;
  onBack: () => void;
}

/** Names across the whole drive. */
export function Search({ wanted, revision, onWanted, onBack, ...actions }: Props) {
  const { account, accounts } = actions;
  const [listing, setListing] = useState<Listing | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let live = true;
    setError(null);
    everything(account.id, revision).then(
      (value) => live && setListing(value),
      (reason) => live && setError(String(reason)),
    );
    return () => {
      live = false;
    };
  }, [account.id, revision]);

  const words = wanted.trim().toLowerCase();
  const found = useMemo(
    () =>
      words
        ? (listing?.entries ?? [])
            .filter((entry) => displayName(entry).toLowerCase().includes(words))
            .sort((a, b) => displayName(a).localeCompare(displayName(b)))
        : [],
    [listing, words],
  );

  return (
    <section className="phone-folder" style={driveStyle(account.colorSlot)}>
      <BackBar onBack={onBack}>
        <input
          type="search"
          aria-label={`Search ${account.displayName}`}
          value={wanted}
          onChange={(event) => onWanted(event.target.value)}
          placeholder={`Search ${account.displayName}`}
          autoComplete="off"
          autoFocus
        />
      </BackBar>
      {error && <p className="error" role="alert">{error}</p>}
      {!listing && !error && <p className="muted" role="status">Looking through the whole drive…</p>}
      {listing?.missing.map(({ accountId, reason }) => (
        <p key={accountId} className="notice" title={reason}>
          {accounts.find((each) => each.id === accountId)?.displayName} did not answer, so its files were not searched.
        </p>
      ))}
      {listing && words && (
        <p className="muted" role="status">
          {found.length === 0 ? "Nothing in this drive has that name." : `${found.length} found`}
          {found.length > SHOWN && `, the first ${SHOWN} shown`}
        </p>
      )}
      <FileList {...actions} entries={found.slice(0, SHOWN)} among={listing?.entries ?? []} parentOf={folderOf} showPlace />
    </section>
  );
}
