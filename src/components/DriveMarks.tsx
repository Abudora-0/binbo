import type { Account } from "../api/rclone";
import { FolderIcon } from "./FolderIcon";

/** Which of the combined drives hold something. One is named, several are only marked. */
export function DriveMarks({ drives }: { drives: Account[] }) {
  const names = drives.map((drive) => drive.displayName).join(", ");
  return (
    <span className="drive-marks" title={names}>
      {drives.map((drive) => (
        <FolderIcon key={drive.id} slot={drive.colorSlot} size={16} />
      ))}
      <span className={drives.length > 1 ? "visually-hidden" : undefined}>{names}</span>
    </span>
  );
}
