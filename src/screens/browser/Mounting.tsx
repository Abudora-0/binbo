import { useState } from "react";
import {
  mountDrive,
  openMountHelperPage,
  type Account,
  type MountedDrive,
  type MountStatus,
} from "../../api/rclone";
import { Chips } from "../../components/Chips";
import { Dialog } from "../../components/Dialog";
import { isCombined } from "../../drives";

interface StripProps {
  drive: MountedDrive;
  /** Mounting or unmounting is under way. */
  busy: boolean;
  onOpen: () => void;
  onRetry: () => void;
  onChoose: () => void;
  onUnmount: () => void;
}

/** Where a drive the user asked to have mounted stands. */
export function MountStrip({ drive, busy, onOpen, onRetry, onChoose, onUnmount }: StripProps) {
  if (drive.mounted) {
    return (
      <div className="mount-strip" role="status">
        <span className="pill">Mounted as {drive.letter}:</span>
        <div className="toolbar">
          <button onClick={onOpen} disabled={busy}>Open</button>
          <button onClick={onUnmount} disabled={busy}>Unmount</button>
        </div>
      </div>
    );
  }
  return (
    <div className="notice mount-notice" role="status">
      <span>
        Not mounted as {drive.letter}: right now. {drive.error}
      </span>
      <div className="toolbar">
        <button onClick={onRetry} disabled={busy}>Try again</button>
        <button onClick={onChoose} disabled={busy}>Choose another letter</button>
        <button onClick={onUnmount} disabled={busy}>Stop mounting</button>
      </div>
    </div>
  );
}

interface DialogProps {
  account: Account;
  status: MountStatus;
  onMounted: () => Promise<unknown>;
  onClose: () => void;
}

export function MountDialog({ account, status, onMounted, onClose }: DialogProps) {
  const { freeLetters } = status;
  const [letter, setLetter] = useState(freeLetters.includes("G") ? "G" : (freeLetters[0] ?? ""));

  if (!status.available) {
    return (
      <Dialog title="WinFsp is needed" submitLabel="Open download page" onSubmit={openMountHelperPage} onClose={onClose}>
        <p>A free helper that lets Binbo show a drive as a letter in File Explorer.</p>
        <p className="muted">Install it, then choose Mount again.</p>
      </Dialog>
    );
  }

  return (
    <Dialog
      title={`Mount ${account.displayName}`}
      submitLabel={letter ? `Mount as ${letter}:` : "Mount"}
      canSubmit={letter !== ""}
      onSubmit={async () => {
        await mountDrive(account.id, letter);
        await onMounted();
      }}
      onClose={onClose}
    >
      {freeLetters.length > 0 ? (
        <Chips
          label="Drive letter"
          value={letter}
          options={freeLetters.map((free): [string, string] => [free, `${free}:`])}
          onChange={setLetter}
        />
      ) : (
        <p className="error">Every drive letter is in use.</p>
      )}
      <ul className="ticks muted">
        <li>Shows in File Explorer each time Binbo starts</li>
        <li>Deleted files go to the trash of the drive</li>
        <li>Google Docs, Sheets and Slides do not appear</li>
        {isCombined(account) && <li>If one drive does not answer, its files are missing there without a warning</li>}
      </ul>
    </Dialog>
  );
}
