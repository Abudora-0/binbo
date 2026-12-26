import { useCallback, useEffect, useMemo, useState } from "react";
import { createFolder, listFolder, type Listing } from "../api/rclone";
import { NameDialog } from "../components/Dialog";
import { driveStyle } from "../components/driveStyle";
import { Icon } from "../components/Icon";
import { sortEntries } from "../files";
import { BackBar } from "./BackBar";
import { FileList, type FileActions } from "./FileList";
import { useBackCloses } from "./useBackCloses";

interface Props extends FileActions {
  path: string;
  revision: number;
  onSearch: () => void;
  onBack: () => void;
}

export function Folder({ path, revision, onSearch, onBack, ...actions }: Props) {
  const { account, accounts, copies, onChanged } = actions;
  const [listing, setListing] = useState<Listing | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [naming, setNaming] = useState(false);
  useBackCloses(naming);

  const load = useCallback(() => {
    setError(null);
    listFolder(account.id, path).then(setListing, (reason) => setError(String(reason)));
  }, [account.id, path]);
  useEffect(load, [load, revision]);

  const entries = useMemo(() => sortEntries(listing?.entries ?? []), [listing]);
  const title = path.split("/").pop() || account.displayName;

  return (
    <section className="phone-folder" style={driveStyle(account.colorSlot)}>
      <BackBar onBack={onBack}>
        <div className="phone-title">
          <h1>{title}</h1>
          {path && <p className="muted">{account.displayName}</p>}
        </div>
        <button className="phone-icon" aria-label="Search" onClick={onSearch}>
          <Icon name="search" size={22} />
        </button>
      </BackBar>
      <div className="accent-bar" />
      <div className="phone-tools">
        <button onClick={() => setNaming(true)}>
          <Icon name="plus" /> New folder
        </button>
        <button className="primary" onClick={() => void copies.upload(account.id, path)}>
          <Icon name="upload" /> Upload
        </button>
      </div>
      {error && (
        <div className="notice" role="alert">
          <span>{error}</span>
          <button onClick={load}>Try again</button>
        </div>
      )}
      {listing?.missing.map(({ accountId, reason }) => (
        <p key={accountId} className="notice" title={reason}>
          {accounts.find((each) => each.id === accountId)?.displayName} did not answer, so its files are not shown.
        </p>
      ))}
      {!listing && !error && <p className="muted" role="status">Loading…</p>}
      {listing?.entries.length === 0 && <p className="muted">This folder is empty.</p>}
      <FileList {...actions} entries={entries} among={entries} parentOf={() => path} />
      {naming && (
        <NameDialog
          title="New folder"
          label="Folder name"
          submitLabel="Create"
          onSubmit={(name) => createFolder(account.id, path, name).finally(onChanged)}
          onClose={() => setNaming(false)}
        />
      )}
    </section>
  );
}
