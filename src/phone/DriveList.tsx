import type { Account } from "../api/rclone";
import { driveStyle } from "../components/driveStyle";
import { FolderIcon } from "../components/FolderIcon";
import { freeText, usedPercent, type StorageMap } from "../useStorage";

interface Props {
  accounts: Account[];
  storage: StorageMap;
  problems: Record<number, string>;
  onOpen: (accountId: number) => void;
}

export function DriveList({ accounts, storage, problems, onOpen }: Props) {
  return (
    <>
      <div>
        <h1>Drives</h1>
        <div className="accent-bar" />
      </div>
      {accounts.length === 0 && <p className="muted">No drives on this phone yet.</p>}
      {accounts.map((account) => (
        <button key={account.id} className="phone-drive" style={driveStyle(account.colorSlot)} onClick={() => onOpen(account.id)}>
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
      ))}
    </>
  );
}
