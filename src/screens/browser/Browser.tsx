import { open, save } from "@tauri-apps/plugin-dialog";
import { useMemo, useRef, useState } from "react";
import {
  createFolder,
  downloadItem,
  moveItem,
  mountDrive,
  openDrive,
  openInBrowser,
  renameItem,
  trashItem,
  unmountDrive,
  type Account,
  type Entry,
  type Item,
  type Pair,
} from "../../api/rclone";
import { Dialog, NameDialog } from "../../components/Dialog";
import { AccountEmail } from "../../components/AccountEmail";
import { DriveBadge } from "../../components/DriveBadge";
import { driveStyle } from "../../components/driveStyle";
import { FolderIcon } from "../../components/FolderIcon";
import { Icon } from "../../components/Icon";
import { TransferList } from "../../components/TransferList";
import { displayName, exportSuffix, isNative, joinPath, previewType, sortEntries } from "../../files";
import { plural } from "../../format";
import type { Mounts } from "../../useMounts";
import type { Transfers } from "../../useTransfers";
import { FileTable } from "./FileTable";
import { MountDialog, MountStrip } from "./Mounting";
import { MoveDialog } from "./MoveDialog";
import { Pager, usePaging } from "./paging";
import { PreviewDialog } from "./PreviewDialog";
import { SelectedPanel, type Action } from "./SelectedPanel";
import { useFolder } from "./useFolder";
import { forgetCounts, useFolderCounts } from "./useFolderCounts";

interface Props {
  account: Account;
  accounts: Account[];
  /** "8.9 GB free" and the like. */
  free: string;
  path: string;
  /** Changes when something outside this screen altered the drive. */
  revision: number;
  transfers: Transfers;
  /** The folder pairs on this drive. */
  pairs: Pair[];
  mounts: Mounts;
  /** Set once the user has moved between folders, so the keyboard keeps its place. */
  takeFocus: boolean;
  onNavigate: (path: string) => void;
  onChanged: () => void;
}

type Open = { dialog: "new-folder" | "mount" } | { dialog: "rename" | "move" | "trash"; entry: Entry } | null;

export function Browser(props: Props) {
  const { account, accounts, free, path, revision, transfers, pairs, mounts, takeFocus, onNavigate, onChanged } = props;
  const { entries, error, loading } = useFolder(account.id, path, revision);
  const rows = useMemo(
    // Drive allows two items with one name, so rows are told apart by id.
    () => sortEntries(entries ?? []).map((entry, index) => ({ key: entry.id ?? `${entry.name}:${index}`, entry })),
    [entries],
  );
  const paging = usePaging(`${account.id}:${path}`, rows);
  // Only folders on screen are counted, as each count is a Drive request.
  const onScreen = useMemo(() => paging.visible.map((row) => row.entry), [paging.visible]);
  const countOf = useFolderCounts(account.id, path, onScreen);
  const list = useRef<HTMLDivElement>(null);
  const [focused, setFocused] = useState<string | null>(null);
  const [previewing, setPreviewing] = useState<string | null>(null);
  const [dialog, setDialog] = useState<Open>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [mounting, setMounting] = useState(false);

  const selected = rows.find((row) => row.key === focused)?.entry ?? null;
  const segments = path.split("/").filter(Boolean);
  const title = segments.at(-1) ?? account.displayName;
  const mount = mounts.of(account.id);
  const itemOf = (entry: Entry): Item => {
    const twins = rows.filter((row) => row.entry.name === entry.name && row.entry.isDir === entry.isDir);
    // A shared name is picked by id, as a path would not say which one is meant.
    const id = twins.length > 1 ? entry.id : null;
    return { parent: path, name: entry.name, isDir: entry.isDir, ...(id && { id }) };
  };
  const pairOf = (entry: Entry) => {
    const itemPath = joinPath(path, entry.name);
    return pairs.find(({ remotePath }) => !remotePath || itemPath === remotePath || itemPath.startsWith(`${remotePath}/`));
  };

  const openFolder = (entry: Entry) => entry.isDir && onNavigate(joinPath(path, entry.name));

  async function attempt(work: () => Promise<unknown>) {
    setProblem(null);
    try {
      await work();
    } catch (reason) {
      setProblem(String(reason));
    }
  }

  const upload = () =>
    attempt(async () => {
      const picked = await open({ multiple: true, title: `Upload to ${title}` });
      if (picked) transfers.upload(account.id, path, picked);
    });

  const reread = () => {
    forgetCounts(account.id);
    onChanged();
  };

  const download = (entry: Entry) =>
    attempt(async () => {
      const destination = entry.isDir
        ? await open({ directory: true, title: `Choose where to put ${entry.name}` })
        : await save({ defaultPath: entry.name });
      if (!destination) return;
      const { job, name } = await downloadItem(account.id, itemOf(entry), destination);
      transfers.add({ job, name, accountId: account.id, direction: "download" });
    });

  const showInBrowser = (entry: Entry) => void attempt(() => openInBrowser(entry.id!));

  /** What a double click does. */
  function activate(key: string, entry: Entry) {
    if (entry.isDir) openFolder(entry);
    else if (previewType(entry)) setPreviewing(key);
    else if (isNative(entry) && entry.id) showInBrowser(entry);
  }

  /** Keeps the list on the file being looked at. */
  function showPreview(key: string) {
    setPreviewing(key);
    setFocused(key);
    paging.goTo(Math.floor(rows.findIndex((row) => row.key === key) / paging.size));
  }

  function act(action: Action) {
    if (!selected) return;
    if (action === "open") openFolder(selected);
    else if (action === "preview") setPreviewing(focused);
    else if (action === "download") void download(selected);
    else if (action === "browser") showInBrowser(selected);
    else setDialog({ dialog: action, entry: selected });
  }

  const remount = async (work: () => Promise<unknown>) => {
    setMounting(true);
    await attempt(async () => {
      try {
        await work();
      } finally {
        await mounts.reload();
      }
    });
    setMounting(false);
  };

  /** Runs a change and reloads, also after a failure that may have done part of it. */
  async function change(work: Promise<unknown>) {
    try {
      await work;
    } finally {
      reread();
    }
  }

  const turnTo = (page: number) => {
    setFocused(null);
    // Under the navigation bar counts as out of sight, which the scroll margin covers.
    const rows = list.current!;
    if (rows.getBoundingClientRect().top < parseFloat(getComputedStyle(rows).scrollMarginTop)) rows.scrollIntoView();
    paging.goTo(page);
  };

  return (
    <section className="panel browser" style={driveStyle(account.colorSlot)}>
      <div className="browser-main">
        <div className="split">
          <nav className="crumbs" aria-label="Folder path">
            {[account.displayName, ...segments].map((segment, depth) => (
              <span key={depth}>
                {depth > 0 && <span aria-hidden="true">/</span>}
                <button
                  className="link"
                  aria-current={depth === segments.length ? "page" : undefined}
                  onClick={() => onNavigate(segments.slice(0, depth).join("/"))}
                >
                  {depth === 0 && <FolderIcon slot={account.colorSlot} size={18} />}
                  {segment}
                </button>
              </span>
            ))}
          </nav>
          <div className="toolbar">
            <button className="primary" onClick={upload}>
              <Icon name="upload" />
              Upload
            </button>
            <button onClick={() => setDialog({ dialog: "new-folder" })}>
              <Icon name="folderPlus" />
              New folder
            </button>
            <button onClick={reread} disabled={loading}>
              <Icon name="refresh" />
              Refresh
            </button>
            {mounts.status && !mount && (
              <button onClick={() => setDialog({ dialog: "mount" })}>
                <Icon name="mount" />
                Mount
              </button>
            )}
          </div>
        </div>

        <h1 className="browser-title">{title}</h1>
        <div className="accent-bar" />
        <p className="browser-meta">
          {/* At the top of a drive the title already names it. */}
          {segments.length > 0 && <DriveBadge account={account} />}
          <AccountEmail account={account} />
          <span className="muted">
            {entries ? `${plural(rows.length, "item")} here · ` : ""}
            {free} on this drive
          </span>
        </p>
        {mount && (
          <MountStrip
            drive={mount}
            busy={mounting}
            onOpen={() => void attempt(() => openDrive(account.id))}
            onRetry={() => void remount(() => mountDrive(account.id, mount.letter))}
            onChoose={() => setDialog({ dialog: "mount" })}
            onUnmount={() => void remount(() => unmountDrive(account.id))}
          />
        )}
        {problem && <p className="error" role="alert">{problem}</p>}
        <TransferList transfers={transfers} accounts={accounts} />

        {error && <p className="error" role="alert">{error}</p>}
        {!entries && !error && <Placeholder />}
        {entries && rows.length === 0 && (
          <div className="empty">
            <FolderIcon slot={account.colorSlot} size={72} />
            <strong>This folder is empty</strong>
            <span className="muted">Upload files here, or make a new folder.</span>
          </div>
        )}
        {rows.length > 0 && (
          <div ref={list} className="file-list">
            <FileTable
              rows={paging.visible}
              focused={focused}
              countOf={countOf}
              takeFocus={takeFocus}
              onFocus={setFocused}
              onOpen={activate}
              onUp={segments.length > 0 ? () => onNavigate(segments.slice(0, -1).join("/")) : undefined}
            />
            <p className="muted file-foot">
              {countText(paging.start, paging.visible.length, rows.length)} · Double-click a folder to open it, or a file to
              preview it
            </p>
            <Pager paging={{ ...paging, goTo: turnTo }} />
          </div>
        )}
      </div>

      <SelectedPanel
        account={account}
        entry={selected}
        folder={path}
        count={selected ? countOf(selected.name) : undefined}
        syncedWith={selected ? pairOf(selected)?.localPath : undefined}
        onAction={act}
      />

      {previewing && (
        <PreviewDialog
          account={account}
          folder={path}
          rows={rows}
          current={previewing}
          onShow={showPreview}
          onDownload={(entry) => {
            setPreviewing(null);
            void download(entry);
          }}
          onClose={() => setPreviewing(null)}
        />
      )}
      {dialog?.dialog === "mount" && mounts.status && (
        <MountDialog account={account} status={mounts.status} onMounted={mounts.reload} onClose={() => setDialog(null)} />
      )}
      {dialog?.dialog === "new-folder" && (
        <NameDialog
          title="New folder"
          label="Folder name"
          submitLabel="Create"
          onSubmit={(name) => change(createFolder(account.id, path, name))}
          onClose={() => setDialog(null)}
        />
      )}
      {dialog?.dialog === "rename" && (
        <NameDialog
          title="Rename"
          label="New name"
          submitLabel="Rename"
          initial={displayName(dialog.entry)}
          suffix={exportSuffix(dialog.entry) || undefined}
          onSubmit={(name) => change(renameItem(account.id, itemOf(dialog.entry), name + exportSuffix(dialog.entry)))}
          onClose={() => setDialog(null)}
        />
      )}
      {dialog?.dialog === "move" && (
        <MoveDialog
          accountId={account.id}
          driveName={account.displayName}
          item={itemOf(dialog.entry)}
          onMove={(destination) => change(moveItem(account.id, itemOf(dialog.entry), destination))}
          onClose={() => setDialog(null)}
        />
      )}
      {dialog?.dialog === "trash" && (
        <Dialog
          title="Move to Drive trash?"
          submitLabel="Move to trash"
          tone="trash"
          onSubmit={() => change(trashItem(account.id, itemOf(dialog.entry)))}
          onClose={() => setDialog(null)}
        >
          <p>
            <strong>{displayName(dialog.entry)}</strong>
            {dialog.entry.isDir ? " and everything inside it" : ""} will move to the Drive trash of {account.displayName}.
          </p>
          <p className="muted">You can restore it on drive.google.com.</p>
        </Dialog>
      )}
    </section>
  );
}

/** The shape of a list, while the real one is on its way. */
function Placeholder() {
  return (
    <div className="placeholder" role="status" aria-label="Loading">
      {Array.from({ length: 6 }, (_, index) => (
        <div key={index} className="placeholder-row">
          <span />
          <span />
          <span />
        </div>
      ))}
    </div>
  );
}

function countText(start: number, shown: number, total: number) {
  return shown === total ? plural(total, "item") : `${start + 1} to ${start + shown} of ${total} items`;
}
