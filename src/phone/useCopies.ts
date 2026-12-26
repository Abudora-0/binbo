import { useCallback, useRef, useState } from "react";
import { discardFile, downloadFolder, openFile, pickFiles, saveFile, type Item } from "../api/rclone";
import { useTransfers, type ActiveTransfer } from "../useTransfers";

const AT_ONCE = 2;

/** Uploads and downloads on the phone. `onUploaded` runs when a drive has something new. */
export function useCopies(onUploaded: () => void) {
  const [notice, setNotice] = useState<string | null>(null);
  /** The folders of downloads that are only wanted to be opened. */
  const opening = useRef(new Set<string>());

  const finished = useCallback(
    async ({ direction, local, name, progress }: ActiveTransfer) => {
      if (!local) return;
      try {
        if (direction === "upload") {
          onUploaded();
          await discardFile(local);
        } else if (progress?.success) {
          const file = `${local}/${name}`;
          if (opening.current.delete(local)) {
            await openFile(file);
          } else {
            await saveFile(file);
            setNotice(`Saved ${name} to Downloads/Binbo.`);
          }
        }
      } catch (reason) {
        setNotice(String(reason));
      }
    },
    [onUploaded],
  );

  const transfers = useTransfers(AT_ONCE, finished, true);
  const running = transfers.waiting > 0 || transfers.transfers.some((each) => !each.progress?.finished);
  const fetch = async (accountId: number, item: Item, purpose: "open" | "save") => {
    setNotice(null);
    try {
      const folder = await downloadFolder(purpose);
      if (purpose === "open") opening.current.add(folder);
      transfers.download(accountId, [item], folder);
    } catch (reason) {
      setNotice(String(reason));
    }
  };

  const upload = async (accountId: number, parent: string) => {
    // Seen once the picker closes, as copying a large file in takes a while.
    setNotice("Getting your files ready…");
    try {
      transfers.upload(accountId, parent, await pickFiles());
      setNotice(null);
    } catch (reason) {
      setNotice(String(reason));
    }
  };

  return { transfers, running, notice, dismissNotice: () => setNotice(null), fetch, upload };
}

export type Copies = ReturnType<typeof useCopies>;
