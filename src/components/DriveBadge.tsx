import type { Account } from "../api/rclone";
import { driveStyle } from "./driveStyle";
import { FolderIcon } from "./FolderIcon";

/** Says which account something belongs to. */
export function DriveBadge({ account }: { account: Account }) {
  return (
    <span className="drive-badge" style={driveStyle(account.colorSlot)}>
      <FolderIcon slot={account.colorSlot} size={16} />
      {account.displayName}
    </span>
  );
}
