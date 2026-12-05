import type { Account, Mode } from "../api/rclone";
import { MODE_ARROWS, MODE_LABELS, remoteLabel } from "../screens/sync/labels";
import { AccountEmail } from "./AccountEmail";
import { driveStyle } from "./driveStyle";
import { FolderIcon } from "./FolderIcon";
import { Icon } from "./Icon";
import { PathText } from "./PathText";

interface Props {
  account: Account;
  localPath: string;
  remotePath: string;
  mode: Mode;
}

/** The two ends of a pair, the drive's end in its color. */
export function PairRoute({ account, localPath, remotePath, mode }: Props) {
  return (
    <div className="pair-route" style={driveStyle(account.colorSlot)}>
      <div className="pair-end">
        <span className="pair-where">
          <Icon name="computer" />
          This PC
        </span>
        <strong><PathText path={localPath} /></strong>
      </div>
      <span className="pair-direction">
        <span aria-hidden="true">{MODE_ARROWS[mode]}</span>
        <span className="pill">{MODE_LABELS[mode]}</span>
      </span>
      <div className="pair-end in-drive">
        <span className="pair-where">
          <FolderIcon slot={account.colorSlot} size={18} />
          {account.displayName}
          <AccountEmail account={account} />
        </span>
        <strong><PathText path={remoteLabel(remotePath)} /></strong>
      </div>
    </div>
  );
}
