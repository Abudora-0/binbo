import { useState } from "react";
import { removeAccount, type Account } from "../api/rclone";
import { Dialog } from "../components/Dialog";
import { driveStyle } from "../components/driveStyle";
import { FolderIcon } from "../components/FolderIcon";
import { Icon } from "../components/Icon";
import { isCombined, serviceName } from "../drives";
import { freeText, usedPercent, type StorageMap } from "../useStorage";
import { Sheet } from "./Sheet";
import { useBackCloses } from "./useBackCloses";

interface Props {
  accounts: Account[];
  storage: StorageMap;
  problems: Record<number, string>;
  onOpen: (accountId: number) => void;
  onImport: () => void;
  onRemoved: () => Promise<unknown>;
}

type Asking = { account: Account; what: "actions" | "remove" };

export function DriveList({ accounts, storage, problems, onOpen, onImport, onRemoved }: Props) {
  const [asking, setAsking] = useState<Asking | null>(null);
  const close = () => setAsking(null);
  useBackCloses(asking !== null);

  const chosen = asking?.account;

  return (
    <>
      <div>
        <h1>Drives</h1>
        <div className="accent-bar" />
      </div>
      {accounts.length === 0 && (
        <p className="muted">
          No drives on this phone yet. In Binbo on your PC, choose Add to phone, then press Add from PC here.
        </p>
      )}
      {accounts.map((account) => (
        <div key={account.id} className="phone-drive-card" style={driveStyle(account.colorSlot)}>
          <button className="phone-drive" onClick={() => onOpen(account.id)}>
            <FolderIcon slot={account.colorSlot} size={40} />
            <span className="phone-drive-text">
              <strong>{account.displayName}</strong>
              {account.email && <span className="muted">{account.email}</span>}
              <span className="muted">{freeText(storage[account.id])}</span>
              <span className="phone-meter">
                <span style={{ width: `${usedPercent(storage[account.id])}%` }} />
              </span>
              {problems[account.id] && <span className="error">{problems[account.id]}</span>}
            </span>
          </button>
          <button
            className="phone-drive-more"
            aria-label={`Actions for ${account.displayName}`}
            onClick={() => setAsking({ account, what: "actions" })}
          >
            <Icon name="more" size={22} />
          </button>
        </div>
      ))}
      <div className="phone-drive-buttons">
        <button className={accounts.length === 0 ? "primary" : undefined} onClick={onImport}>
          <Icon name="computer" /> Add from PC
        </button>
      </div>

      {chosen && asking.what === "actions" && (
        <Sheet
          title={chosen.displayName}
          details={serviceName(chosen)}
          icon={<FolderIcon slot={chosen.colorSlot} size={36} />}
          onClose={close}
        >
          <button className="trash" onClick={() => setAsking({ account: chosen, what: "remove" })}>
            <Icon name="trash" /> Remove from this phone
          </button>
        </Sheet>
      )}
      {chosen && asking.what === "remove" && (
        <Dialog
          title={`Remove ${chosen.displayName}?`}
          submitLabel="Remove"
          tone="trash"
          onSubmit={async () => {
            await removeAccount(chosen.id);
            await onRemoved();
          }}
          onClose={close}
        >
          <p>
            {isCombined(chosen)
              ? "The drives in it stay on this phone and show on their own."
              : "Binbo forgets this drive on this phone."}
          </p>
          <p className="helper-line">
            <Icon name="check" />
            No files are changed or deleted
          </p>
        </Dialog>
      )}
    </>
  );
}
