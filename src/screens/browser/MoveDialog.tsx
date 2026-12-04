import { useState } from "react";
import type { Item } from "../../api/rclone";
import { Dialog } from "../../components/Dialog";
import { FolderPicker } from "../../components/FolderPicker";
import { joinPath } from "../../files";

interface Props {
  accountId: number;
  driveName: string;
  item: Item;
  onMove: (destination: string) => Promise<unknown>;
  onClose: () => void;
}

export function MoveDialog({ accountId, driveName, item, onMove, onClose }: Props) {
  const [path, setPath] = useState(item.parent);

  return (
    <Dialog
      title={`Move ${item.name}`}
      submitLabel="Move here"
      canSubmit={path !== item.parent}
      onSubmit={() => onMove(path)}
      onClose={onClose}
    >
      <FolderPicker
        accountId={accountId}
        driveName={driveName}
        path={path}
        hidden={item.isDir ? joinPath(item.parent, item.name) : undefined}
        onPath={setPath}
      />
    </Dialog>
  );
}
