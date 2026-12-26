import { useState } from "react";
import { moveItem, openInBrowser, renameItem, trashItem, type Account, type Entry } from "../api/rclone";
import { NameDialog } from "../components/Dialog";
import { FileIcon } from "../components/FileIcon";
import { Icon } from "../components/Icon";
import { holdersOf, isCombined } from "../drives";
import { displayName, exportSuffix, extensionOf, isNative, itemOf, joinPath, kindOf, previewType } from "../files";
import { formatChanged, formatSize } from "../format";
import { MoveDialog } from "../screens/browser/MoveDialog";
import { TrashDialog } from "../screens/browser/TrashDialog";
import type { Preview } from "./PhoneApp";
import { Sheet } from "./Sheet";
import { useBackCloses } from "./useBackCloses";
import type { Copies } from "./useCopies";

export interface FileActions {
  account: Account;
  accounts: Account[];
  copies: Copies;
  onFolder: (path: string) => void;
  onPreview: (preview: Preview) => void;
  /** After a change to the drive, whether or not all of it worked. */
  onChanged: () => void;
}

interface Props extends FileActions {
  entries: Entry[];
  /** Everything listed with them, to tell apart items that share a name. */
  among: Entry[];
  parentOf: (entry: Entry) => string;
  /** Says where each one is, for a list drawn from many folders. */
  showPlace?: boolean;
}

type Asking = { entry: Entry; what: "actions" | "rename" | "move" | "trash" };

export function FileList({ entries, among, parentOf, showPlace, ...actions }: Props) {
  const { account, accounts, copies, onFolder, onPreview, onChanged } = actions;
  const [asking, setAsking] = useState<Asking | null>(null);
  const [error, setError] = useState<string | null>(null);
  const close = () => setAsking(null);
  useBackCloses(asking !== null);

  const itemFor = (entry: Entry) => itemOf(entry, parentOf(entry), among);
  const canShow = (entry: Entry) => {
    const type = previewType(entry);
    return type === "image" || type === "text" || type === "pdf";
  };
  const preview = (entry: Entry) => onPreview({ entry, parent: parentOf(entry), file: itemFor(entry).id ?? null });
  const tap = (entry: Entry) => {
    if (entry.isDir) onFolder(joinPath(parentOf(entry), entry.name));
    else if (canShow(entry)) preview(entry);
    else setAsking({ entry, what: "actions" });
  };

  const change = (work: Promise<unknown>) => work.finally(onChanged);
  const chosen = asking?.entry;
  const places = isCombined(account) ? holdersOf(account, accounts) : [account];

  return (
    <>
      {error && <p className="error" role="alert">{error}</p>}
      <ul className="phone-list">
        {entries.map((entry) => (
          <li key={`${entry.drives[0]}:${entry.isDir}:${entry.id ?? entry.path}`}>
            <button className="phone-row" onClick={() => tap(entry)}>
              <FileIcon kind={kindOf(entry)} extension={extensionOf(entry.name)} hollow={isNative(entry)} />
              <span className="phone-row-text">
                <span>{displayName(entry)}</span>
                <span className="muted">{showPlace ? `in /${parentOf(entry)}` : details(entry)}</span>
              </span>
            </button>
            <button
              className="phone-more"
              aria-label={`Actions for ${displayName(entry)}`}
              onClick={() => setAsking({ entry, what: "actions" })}
            >
              <Icon name="more" size={22} />
            </button>
          </li>
        ))}
      </ul>

      {chosen && asking.what === "actions" && (
        <Sheet
          title={displayName(chosen)}
          details={details(chosen)}
          icon={<FileIcon kind={kindOf(chosen)} extension={extensionOf(chosen.name)} hollow={isNative(chosen)} />}
          onClose={close}
        >
          {canShow(chosen) && (
            <button onClick={() => { close(); preview(chosen); }}>
              <Icon name="eye" /> Preview
            </button>
          )}
          {isNative(chosen) && chosen.id && (
            <button
              onClick={() => {
                close();
                openInBrowser(chosen.id!).catch((reason) => setError(String(reason)));
              }}
            >
              <Icon name="external" /> Open in browser
            </button>
          )}
          {!chosen.isDir && !isNative(chosen) && (
            <button onClick={() => { close(); void copies.fetch(account.id, itemFor(chosen), "open"); }}>
              <Icon name="open" /> Open with another app
            </button>
          )}
          {!chosen.isDir && (
            <button onClick={() => { close(); void copies.fetch(account.id, itemFor(chosen), "save"); }}>
              <Icon name="download" /> Download
            </button>
          )}
          <button onClick={() => setAsking({ entry: chosen, what: "rename" })}>
            <Icon name="rename" /> Rename
          </button>
          <button onClick={() => setAsking({ entry: chosen, what: "move" })}>
            <Icon name="move" /> Move
          </button>
          <button className="trash" onClick={() => setAsking({ entry: chosen, what: "trash" })}>
            <Icon name="trash" /> Move to trash
          </button>
        </Sheet>
      )}

      {chosen && asking.what === "rename" && (
        <NameDialog
          title="Rename"
          label="New name"
          submitLabel="Rename"
          initial={displayName(chosen)}
          suffix={exportSuffix(chosen) || undefined}
          onSubmit={(name) => change(renameItem(account.id, itemFor(chosen), name + exportSuffix(chosen)))}
          onClose={close}
        />
      )}
      {chosen && asking.what === "move" && (
        <MoveDialog
          accountId={account.id}
          driveName={account.displayName}
          parent={parentOf(chosen)}
          items={[itemFor(chosen)]}
          onMove={(destination) => change(moveItem(account.id, itemFor(chosen), destination))}
          onClose={close}
        />
      )}
      {chosen && asking.what === "trash" && (
        <TrashDialog
          entries={[chosen]}
          places={places.filter((place) => !isCombined(account) || chosen.drives.includes(place.id))}
          onSubmit={() => change(trashItem(account.id, itemFor(chosen)))}
          onClose={close}
        />
      )}
    </>
  );
}

function details(entry: Entry) {
  const size = entry.isDir || isNative(entry) ? null : formatSize(entry.size);
  return [size, formatChanged(entry.modTime)].filter(Boolean).join(" · ");
}
