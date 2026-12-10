import { installUpdate } from "../api/rclone";
import { Dialog } from "./Dialog";

export function UpdateDialog({ version, onClose }: { version: string; onClose: () => void }) {
  return (
    <Dialog
      title={`Binbo ${version} is out`}
      submitLabel="Update now"
      cancelLabel="Later"
      onSubmit={installUpdate}
      onClose={onClose}
    >
      <p className="muted">
        Binbo downloads it, closes and opens again. Your drives, pairs and settings stay as they are.
      </p>
    </Dialog>
  );
}
