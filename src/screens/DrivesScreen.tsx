import { useState } from "react";
import {
  reconnectAccount,
  removeAccount,
  renameAccount,
  type Account,
  type GoogleClient,
  type Login,
} from "../api/rclone";
import { AccountEmail } from "../components/AccountEmail";
import { Dialog, NameDialog } from "../components/Dialog";
import { DriveBadge } from "../components/DriveBadge";
import { driveStyle } from "../components/driveStyle";
import { FolderIcon } from "../components/FolderIcon";
import { Icon } from "../components/Icon";
import { SpaceMeter } from "../components/SpaceMeter";
import { canSignIn, combinedWith, holdersOf, isCombined, serviceName, SERVICES, type ServiceName } from "../drives";
import { formatSize } from "../format";
import { freeText, totalText, type StorageMap, type StorageState } from "../useStorage";
import type { SignIn } from "../useSignIn";
import { AddAccount } from "./AddAccount";
import { combinable, CombineDialog } from "./CombineDialog";
import { PhoneDialog } from "./PhoneDialog";
import { GoogleConnection } from "./GoogleConnection";
import { isFilled, LoginFields, loginFor } from "./LoginFields";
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

type Open =
  | { dialog: "rename" | "remove" | "reconnect" | "members"; account: Account }
  | { dialog: "combine" | "phone" }
  | null;

export function DrivesScreen(props: Props) {
  const { accounts, storage, problems, client, ready, signIn, onClientSaved, onAccountsChanged, onOpen } = props;
  const [open, setOpen] = useState<Open>(null);
  const [service, setService] = useState<ServiceName>("gdrive");
  const googleReady = client.clientId !== null && client.hasSecret;
  const close = () => setOpen(null);

  const reconnect = (account: Account, login: Login | null) =>
    signIn.run(account.id, account.provider, async () => {
      try {
        await reconnectAccount(account.id, login);
      } finally {
        // Its pairs may be waiting for review even when the last check failed.
        await props.onReconnected(account.id);
      }
    });

  // Combined drives first, as those are what the user works with.
  const cards = [...accounts.filter(isCombined), ...accounts.filter((account) => !isCombined(account))];
  const free = combinable(accounts, null);

  return (
    <>
      <section className="panel">
        <div className="split">
          <h1>Your drives</h1>
          <div className="split-buttons">
            {accounts.length > 0 && (
              <button onClick={() => setOpen({ dialog: "phone" })} disabled={!ready}>
                <Icon name="phone" />
                Add to phone
              </button>
            )}
            {free.length >= 2 && (
              <button className="primary" onClick={() => setOpen({ dialog: "combine" })}>
                <Icon name="combine" />
                Show as one drive
              </button>
            )}
          </div>
        </div>
        <div className="accent-bar" />
        <p className="muted">
          {accounts.length > 0 ? totalText(accounts, storage) : "Pick a service to add your first drive."}
        </p>
        <ul className="drive-cards">
          {cards.map((account) => (
            <DriveCard
              key={account.id}
              account={account}
              accounts={accounts}
              storage={storage}
              problem={signIn.failure?.target === account.id ? signIn.failure.message : problems[account.id]}
              signIn={signIn}
              ready={ready}
              canReconnect={ready && signIn.pending === null && (account.provider !== "gdrive" || client.hasSecret)}
              onOpen={() => onOpen(account.id)}
              onAsk={(dialog) => setOpen({ dialog, account })}
            />
          ))}
          <li className="drive-card add-drive">
            <AddAccount
              service={service}
              googleReady={googleReady}
              disabled={!ready}
              signIn={signIn}
              onService={setService}
              onAdded={props.onAdded}
            />
          </li>
        </ul>
      </section>

      {/* Needed before the first Google sign-in. Afterwards it lives in Settings. */}
      {!googleReady && service === "gdrive" && <GoogleConnection client={client} onSaved={onClientSaved} />}

      {open?.dialog === "combine" && (
        <CombineDialog
          accounts={accounts}
          storage={storage}
          drive={null}
          onDone={(created) => props.onAdded(created!)}
          onClose={close}
        />
      )}
      {open?.dialog === "phone" && <PhoneDialog accounts={accounts} onClose={close} />}
      {open?.dialog === "members" && (
        <CombineDialog accounts={accounts} storage={storage} drive={open.account} onDone={onAccountsChanged} onClose={close} />
      )}
      {open?.dialog === "rename" && (
        <NameDialog
          title="Rename drive"
          label="Name in Binbo"
          submitLabel="Rename"
          initial={open.account.displayName}
          onSubmit={async (name) => {
            await renameAccount(open.account.id, name);
            await onAccountsChanged();
          }}
          onClose={close}
        />
      )}
      {open?.dialog === "reconnect" && (
        <ReconnectDialog
          account={open.account}
          // The card shows the wait, so the dialog need not stay open for it.
          onSubmit={(login) => void reconnect(open.account, login)}
          onClose={close}
        />
      )}
      {open?.dialog === "remove" && (
        <RemoveDialog
          account={open.account}
          onSubmit={async () => {
            await removeAccount(open.account.id);
            await onAccountsChanged();
          }}
          onClose={close}
        />
      )}
    </>
  );
}

interface CardProps {
  account: Account;
  accounts: Account[];
  storage: StorageMap;
  problem: string | undefined;
  signIn: SignIn;
  ready: boolean;
  canReconnect: boolean;
  onOpen: () => void;
  onAsk: (dialog: "rename" | "remove" | "reconnect" | "members") => void;
}

function DriveCard(props: CardProps) {
  const { account, accounts, storage, problem, signIn, ready, canReconnect, onOpen, onAsk } = props;
  const combined = isCombined(account);
  const parent = combinedWith(account, accounts);
  const waiting = signIn.pending?.target === account.id;

  return (
    <li className={combined ? "drive-card combined" : "drive-card"} style={driveStyle(account.colorSlot)}>
      <div className="drive-title">
        <FolderIcon slot={account.colorSlot} size={46} />
        <div>
          <h2>{account.displayName}</h2>
          <AccountEmail account={account} />
        </div>
      </div>
      <p className="drive-labels">
        <span className="pill in-drive">{serviceName(account)}</span>
        {parent && <span className="pill part-of">In {parent.displayName}</span>}
        {combined && holdersOf(account, accounts).map((holder) => <DriveBadge key={holder.id} account={holder} />)}
      </p>
      <div className="drive-space">
        <p className="drive-free">{freeText(storage[account.id])}</p>
        <SpaceMeter account={account} accounts={accounts} storage={storage} />
        <p className="muted">{usedText(storage[account.id])}</p>
      </div>
      {waiting && <SignInWaiting provider={account.provider} link={signIn.link} />}
      {!waiting && problem && <p className="error" role="alert">{problem}</p>}
      <div className="drive-buttons">
        <button className="primary" onClick={onOpen}>
          <Icon name="open" />
          Browse files
        </button>
        <button onClick={() => onAsk("rename")}>Rename</button>
        {combined ? (
          <button onClick={() => onAsk("members")}>Choose drives</button>
        ) : (
          canSignIn(account) && <button onClick={() => onAsk("reconnect")} disabled={!canReconnect}>Reconnect</button>
        )}
        <button
          onClick={() => onAsk("remove")}
          disabled={!ready || parent !== undefined}
          title={parent && `Take it out of ${parent.displayName} first`}
        >
          {combined ? "Separate" : "Remove"}
        </button>
      </div>
    </li>
  );
}

interface ReconnectProps {
  account: Account;
  onSubmit: (login: Login | null) => void;
  onClose: () => void;
}

function ReconnectDialog({ account, onSubmit, onClose }: ReconnectProps) {
  const service = account.provider as ServiceName;
  const [login, setLogin] = useState<Login>(() => loginFor(account));
  const typed = SERVICES[service].typed !== undefined;
  return (
    <Dialog
      title={`Reconnect ${account.displayName}?`}
      submitLabel="Sign in again"
      canSubmit={!typed || isFilled(service, login)}
      onSubmit={async () => onSubmit(typed ? login : null)}
      onClose={onClose}
    >
      {typed ? (
        <LoginFields service={service} login={login} onChange={setLogin} />
      ) : (
        <p>
          Sign in with the same account as before
          {account.email && <>: <strong>{account.email}</strong></>}.
        </p>
      )}
      <p className="muted">Sync pairs stay, and wait for a new review.</p>
    </Dialog>
  );
}

interface RemoveProps {
  account: Account;
  onSubmit: () => Promise<unknown>;
  onClose: () => void;
}

function RemoveDialog({ account, onSubmit, onClose }: RemoveProps) {
  const combined = isCombined(account);
  return (
    <Dialog
      title={combined ? `Separate ${account.displayName}?` : `Remove ${account.displayName}?`}
      submitLabel={combined ? "Separate" : "Remove"}
      tone="trash"
      onSubmit={onSubmit}
      onClose={onClose}
    >
      <p>
        {combined
          ? "Its drives show on their own again. Sync pairs made on the combined drive are forgotten."
          : "Binbo forgets this drive and its sync pairs on this PC."}
      </p>
      <p className="helper-line">
        <Icon name="check" />
        No files are changed or deleted
      </p>
      {!combined && (
        <p className="muted">
          {account.provider === "gdrive" ? (
            <>To withdraw access too: <span className="path">myaccount.google.com/permissions</span></>
          ) : (
            `To withdraw access too, use the security settings of ${SERVICES[account.provider as ServiceName].name}.`
          )}
        </p>
      )}
    </Dialog>
  );
}

function usedText(state: StorageState | undefined) {
  if (typeof state !== "object" || state.used === null) return "";
  return state.total === null ? `${formatSize(state.used)} used` : `${formatSize(state.used)} of ${formatSize(state.total)} used`;
}
