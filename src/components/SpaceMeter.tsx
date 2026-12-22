import type { Account } from "../api/rclone";
import { holdersOf } from "../drives";
import { usedPercent, type StorageMap } from "../useStorage";
import { driveStyle } from "./driveStyle";

interface Props {
  account: Account;
  accounts: Account[];
  storage: StorageMap;
}

/** How full a drive is. A combined one shows a piece for each part, as wide as it is large. */
export function SpaceMeter({ account, accounts, storage }: Props) {
  return (
    <span className="space-meter">
      {holdersOf(account, accounts).map((holder) => {
        const state = storage[holder.id];
        return (
          <span
            key={holder.id}
            className="meter"
            style={{ ...driveStyle(holder.colorSlot), flexGrow: (typeof state === "object" && state.total) || 1 }}
            title={holder.displayName}
          >
            <span style={{ width: `${usedPercent(state)}%` }} />
          </span>
        );
      })}
    </span>
  );
}
