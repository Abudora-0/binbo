import type { Account, MountStatus } from "../api/rclone";
import { freeText, usedPercent, type StorageMap } from "../useStorage";
import { AccountEmail } from "./AccountEmail";
import { driveStyle } from "./driveStyle";

interface Props {
  accounts: Account[];
  activeId: number;
  storage: StorageMap;
  mounts: MountStatus | null;
  onPick: (id: number) => void;
}

export function DriveTabs({ accounts, activeId, storage, mounts, onPick }: Props) {
  return (
    <nav className="tabs" aria-label="Drives">
      {accounts.map((account, index) => {
        const active = account.id === activeId;
        const mount = mounts?.drives.find((drive) => drive.accountId === account.id && drive.mounted);
        return (
          <button
            key={account.id}
            className="tab"
            aria-pressed={active}
            onClick={() => onPick(account.id)}
            style={{ ...driveStyle(account.colorSlot), zIndex: active ? accounts.length + 1 : accounts.length - index }}
          >
            <span className="tab-name">
              {account.displayName}
              {mount && <span className="tab-letter">{mount.letter}:</span>}
            </span>
            <AccountEmail account={account} />
            <span className="tab-free">{freeText(storage[account.id])}</span>
            <span className="tab-bar">
              <span style={{ width: `${usedPercent(storage[account.id])}%` }} />
            </span>
          </button>
        );
      })}
    </nav>
  );
}
