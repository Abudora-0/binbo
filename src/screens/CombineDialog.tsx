import { useState } from "react";
import { createCombined, updateCombined, type Account } from "../api/rclone";
import { Dialog } from "../components/Dialog";
import { FolderIcon } from "../components/FolderIcon";
import { combinedWith, isCombined, serviceName } from "../drives";
import { formatSize } from "../format";
import { freeText, type StorageMap } from "../useStorage";

interface Props {
  accounts: Account[];
  storage: StorageMap;
  /** The combined drive being changed, or null for a new one. */
  drive: Account | null;
  onDone: (created: Account | null) => Promise<unknown>;
  onClose: () => void;
}

/** Drives a combined drive could be made of: those not in another one. */
export const combinable = (accounts: Account[], drive: Account | null) =>
  accounts.filter((account) => {
    const other = combinedWith(account, accounts);
    // Backblaze reports no free space, so it would get every new file.
    return account.provider !== "backblaze" && !isCombined(account) && (!other || other.id === drive?.id);
  });

export function CombineDialog({ accounts, storage, drive, onDone, onClose }: Props) {
  const choices = combinable(accounts, drive);
  const [name, setName] = useState("All my files");
  const [members, setMembers] = useState(drive?.members ?? choices.map((account) => account.id));
  const totals = members.map((id) => storage[id]).map((state) => (typeof state === "object" ? state.total : null));
  const total = totals.every((bytes) => bytes !== null) ? totals.reduce((sum, bytes) => sum + bytes, 0) : null;

  const toggle = (id: number) =>
    setMembers(members.includes(id) ? members.filter((other) => other !== id) : [...members, id]);

  return (
    <Dialog
      title={drive ? `Drives in ${drive.displayName}` : "Combine drives"}
      submitLabel={drive ? "Save" : "Combine"}
      canSubmit={members.length >= 2 && name.trim() !== ""}
      onSubmit={async () => {
        if (drive) await updateCombined(drive.id, members);
        await onDone(drive ? null : await createCombined(name, members));
      }}
      onClose={onClose}
    >
      {!drive && (
        <label className="field">
          <span className="eyebrow">Name</span>
          <input value={name} onChange={(e) => setName(e.target.value)} maxLength={40} spellCheck={false} />
        </label>
      )}
      <div className="member-list" role="group" aria-label="Drives to combine">
        {choices.map((account) => (
          <label key={account.id} className="check member">
            <input type="checkbox" checked={members.includes(account.id)} onChange={() => toggle(account.id)} />
            <FolderIcon slot={account.colorSlot} />
            <span>
              <strong>{account.displayName}</strong>
              <span className="muted">{serviceName(account)}</span>
            </span>
            <span className="muted">{freeText(storage[account.id])}</span>
          </label>
        ))}
      </div>
      <p className="combine-total">
        <strong>{total === null ? "One drive" : `${formatSize(total)} in one drive`}</strong>
        <span className="muted">
          {drive
            ? "Its sync pairs wait for a new review."
            : "Files stay where they are. New ones go to the drive with the most room."}
        </span>
      </p>
    </Dialog>
  );
}
