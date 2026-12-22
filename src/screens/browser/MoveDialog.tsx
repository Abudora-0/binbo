import { useState } from "react";
import type { Item } from "../../api/rclone";
import { Dialog, type DialogWork } from "../../components/Dialog";
import { FolderPicker } from "../../components/FolderPicker";
import { joinPath } from "../../files";

interface Props extends Omit<DialogWork, "onSubmit"> {
  accountId: number;
  driveName: string;
  /** All from the same folder. */
  parent: string;
  items: Item[];
  onMove: (destination: string) => Promise<unknown>;
}

export function MoveDialog({ accountId, driveName, parent, items, onMove, ...work }: Props) {
  const [path, setPath] = useState(parent);

  return (
    <Dialog
      title={items.length === 1 ? `Move ${items[0]!.name}` : `Move ${items.length} items`}
      submitLabel="Move here"
      canSubmit={path !== parent}
      onSubmit={() => onMove(path)}
      {...work}
    >
      <FolderPicker
        accountId={accountId}
        driveName={driveName}
        path={path}
        hidden={items.filter((item) => item.isDir).map((item) => joinPath(parent, item.name))}
        onPath={setPath}
      />
    </Dialog>
  );
}
