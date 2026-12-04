import { useState } from "react";
import { removeAccount, renameAccount, type Account, type GoogleClient } from "../api/rclone";
import { Dialog, NameDialog } from "../components/Dialog";
import { driveStyle } from "../components/driveStyle";
import { FolderIcon } from "../components/FolderIcon";
import { formatSize } from "../format";
import { freeText, totalText, usedPercent, type StorageMap, type StorageState } from "../useStorage";
import { AddAccount } from "./AddAccount";
import { GoogleConnection } from "./GoogleConnection";

interface Props {
  accounts: Account[];
  storage: StorageMap;
  client: GoogleClient;
  ready: boolean;
  onClientSaved: () => void;
  onAccountsChanged: () => Promise<unknown>;
  onOpen: (id: number) => void;
}

export function DrivesScreen({ accounts, storage, client, ready, onClientSaved, onAccountsChanged, onOpen }: Props) {
  const [renaming, setRenaming] = useState<Account | null>(null);
  const [removing, setRemoving] = useState<Account | null>(null);

  return (
    <>
      <section className="panel">
        <h1>Your drives</h1>
        <div className="accent-bar" />
        {accounts.length > 0 ? (
          <>
            <p className="muted">{totalText(accounts, storage)}</p>
            <ul className="drive-cards">
              {accounts.map((account) => (
                <li key={account.id} className="drive-card" style={driveStyle(account.colorSlot)}>
                  <div className="drive-title">
                    <FolderIcon slot={account.colorSlot} size={34} />
                    <h2>{account.displayName}</h2>
                  </div>
                  <span className="meter">
                    <span style={{ width: `${usedPercent(storage[account.id])}%` }} />
                  </span>
                  <p className="split">
                    <span className="muted">{usedText(storage[account.id])}</span>
                    <strong>{freeText(storage[account.id])}</strong>
                  </p>
                  <div className="drive-buttons">
                    <button className="primary" onClick={() => onOpen(account.id)}>Browse</button>
                    <button onClick={() => setRenaming(account)}>Rename</button>
                    <button onClick={() => setRemoving(account)} disabled={!ready}>Remove</button>
                  </div>
                </li>
              ))}
            </ul>
          </>
        ) : (
          <p className="muted">Add your first Google account below.</p>
        )}
        <AddAccount
          disabled={!ready || !client.hasSecret}
          onAdded={async (account) => {
            await onAccountsChanged();
            onOpen(account.id);
          }}
        />
      </section>

      {/* Needed before the first sign-in. Afterwards it lives in Settings. */}
      {!(client.clientId && client.hasSecret) && <GoogleConnection client={client} onSaved={onClientSaved} />}

      {renaming && (
        <NameDialog
          title="Rename drive"
          label="Name in Binbo"
          submitLabel="Rename"
          initial={renaming.displayName}
          onSubmit={async (name) => {
            await renameAccount(renaming.id, name);
            await onAccountsChanged();
          }}
          onClose={() => setRenaming(null)}
        />
      )}
      {removing && (
        <Dialog
          title={`Remove ${removing.displayName}?`}
          submitLabel="Remove"
          tone="trash"
          onSubmit={async () => {
            await removeAccount(removing.id);
            await onAccountsChanged();
          }}
          onClose={() => setRemoving(null)}
        >
          <p>Binbo forgets this account and its sync pairs on this PC. Nothing in Drive is changed or deleted.</p>
          <p className="muted">
            To withdraw access completely, also remove Binbo at <span className="path">myaccount.google.com/permissions</span>
          </p>
        </Dialog>
      )}
    </>
  );
}

function usedText(state: StorageState | undefined) {
  if (typeof state !== "object" || state.used === null) return "";
  return state.total === null ? `${formatSize(state.used)} used` : `${formatSize(state.used)} of ${formatSize(state.total)} used in Drive`;
}
