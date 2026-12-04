import { useState } from "react";
import {
  reconnectAccount,
  removeAccount,
  renameAccount,
  type Account,
  type GoogleClient,
} from "../api/rclone";
import { Dialog, NameDialog } from "../components/Dialog";
import { driveStyle } from "../components/driveStyle";
import { FolderIcon } from "../components/FolderIcon";
import { formatSize } from "../format";
import { freeText, totalText, usedPercent, type StorageMap, type StorageState } from "../useStorage";
import type { SignIn } from "../useSignIn";
import { AddAccount } from "./AddAccount";
import { GoogleConnection } from "./GoogleConnection";
import { SignInWaiting } from "./SignInWaiting";

interface Props {
  accounts: Account[];
  storage: StorageMap;
  problems: Record<number, string>;
  client: GoogleClient;
  ready: boolean;
  signIn: SignIn;
  onClientSaved: () => void;
  onAccountsChanged: () => Promise<unknown>;
  onAdded: (account: Account) => Promise<unknown>;
  onReconnected: (id: number) => Promise<unknown>;
  onOpen: (id: number) => void;
}

export function DrivesScreen(props: Props) {
  const { accounts, storage, problems, client, ready, signIn, onClientSaved, onAccountsChanged, onOpen } = props;
  const [renaming, setRenaming] = useState<Account | null>(null);
  const [removing, setRemoving] = useState<Account | null>(null);
  const [reconnecting, setReconnecting] = useState<Account | null>(null);
  const canSignIn = ready && client.hasSecret;

  const reconnect = (id: number) =>
    signIn.run(id, async () => {
      try {
        await reconnectAccount(id);
      } finally {
        // Its pairs may be waiting for review even when the last check failed.
        await props.onReconnected(id);
      }
    });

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
                    <button onClick={() => setReconnecting(account)} disabled={!canSignIn || signIn.pending !== null}>
                      Reconnect
                    </button>
                    <button onClick={() => setRemoving(account)} disabled={!ready}>Remove</button>
                  </div>
                  {signIn.pending?.target === account.id ? (
                    <SignInWaiting link={signIn.link} />
                  ) : (
                    <DriveProblem
                      message={
                        signIn.failure?.target === account.id ? signIn.failure.message : problems[account.id]
                      }
                    />
                  )}
                </li>
              ))}
            </ul>
          </>
        ) : (
          <p className="muted">Add your first Google account below.</p>
        )}
        <AddAccount disabled={!canSignIn} signIn={signIn} onAdded={props.onAdded} />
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
      {reconnecting && (
        <Dialog
          title={`Reconnect ${reconnecting.displayName}?`}
          submitLabel="Sign in again"
          onSubmit={async () => {
            // The card shows the wait, so the dialog need not stay open for it.
            void reconnect(reconnecting.id);
          }}
          onClose={() => setReconnecting(null)}
        >
          <p>Your browser opens so you can sign in. Choose the same Google account as before.</p>
          <p className="muted">Sync pairs and their history stay. Each pair waits for a new review before it runs.</p>
        </Dialog>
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

function DriveProblem({ message }: { message: string | undefined }) {
  return message ? <p className="error" role="alert">{message}</p> : null;
}

function usedText(state: StorageState | undefined) {
  if (typeof state !== "object" || state.used === null) return "";
  return state.total === null ? `${formatSize(state.used)} used` : `${formatSize(state.used)} of ${formatSize(state.total)} used in Drive`;
}
