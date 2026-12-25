import { open, save } from "@tauri-apps/plugin-dialog";
import { useEffect, useMemo, useRef, useState } from "react";
import {
  createFolder,
  downloadFile,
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
import { runBatch } from "../../batch";
import { NameDialog } from "../../components/Dialog";
import { AccountEmail } from "../../components/AccountEmail";
import { DriveBadge } from "../../components/DriveBadge";
import { driveStyle } from "../../components/driveStyle";
import { FolderIcon } from "../../components/FolderIcon";
import { Icon } from "../../components/Icon";
import { TransferList } from "../../components/TransferList";
import { holdersOf, isCombined } from "../../drives";
import {
  displayName,
  exportSuffix,
  isNative,
  joinPath,
  previewType,
  sortEntries,
  type Sort,
  type SortKey,
} from "../../files";
import { plural } from "../../format";
import type { Mounts } from "../../useMounts";
import type { Transfers } from "../../useTransfers";
import { FileTable } from "./FileTable";
import { MountDialog, MountStrip } from "./Mounting";
import { MoveDialog } from "./MoveDialog";
import { countText, Pager, usePaging } from "./paging";
import { Placeholder } from "./Placeholder";
import { PreviewDialog } from "./PreviewDialog";
import { folderOf, SearchResults } from "./Search";
import { SelectedPanel, type Action } from "./SelectedPanel";
import { SelectionPanel } from "./SelectionPanel";
import { TrashDialog } from "./TrashDialog";
import { useFolder } from "./useFolder";
import { useFolderCounts } from "./useFolderCounts";
import { useSelection } from "./useSelection";

/** Enough to get through a long list, without crowding the service. */
const TRASH_AT_ONCE = 4;

interface Props {
  account: Account;
  accounts: Account[];
  /** "8.9 GB free" and the like. */
  free: string;
  path: string;
  /** Changes when something outside this screen altered the drive. */
  revision: number;
  transfers: Transfers;
  /** The folder pairs that reach this drive. */
  pairs: Pair[];
  mounts: Mounts;
  /** Set once the user has moved between folders, so the keyboard keeps its place. */
  takeFocus: boolean;
  onNavigate: (path: string) => void;
  onChanged: () => void;
  onTrash: () => void;
}

type Open =
  | { dialog: "new-folder" | "mount" }
  | { dialog: "rename"; entry: Entry }
  | { dialog: "move" | "trash"; entries: Entry[] }
  | null;

/** Kept from one folder to the next, as each folder is a fresh screen. */
let lastSort: Sort = { by: "name", descending: false };
/** An item found by searching, to be picked once its folder is shown. */
let found: { accountId: number; path: string } | null = null;

export function Browser(props: Props) {
  const { account, accounts, free, path, revision, transfers, pairs, mounts, takeFocus, onNavigate, onChanged, onTrash } = props;
  const { entries, missing, error, loading } = useFolder(account.id, path, revision);
  const [sort, setSort] = useState(lastSort);
  const [wanted, setWanted] = useState("");
  const searching = wanted.trim() !== "";
  const rows = useMemo(
    () =>
      // A name can be there twice, and two services can use the same id.
      sortEntries(entries ?? [], sort).map((entry) => ({
        key: `${entry.drives[0]}:${entry.isDir}:${entry.id ?? entry.name}`,
        entry,
      })),
    [entries, sort],
  );
  const paging = usePaging(`${account.id}:${path}`, rows);
  // Only folders on screen are counted, as each count is a Drive request.
  const onScreen = useMemo(() => paging.visible.map((row) => row.entry), [paging.visible]);
  const countOf = useFolderCounts(account.id, path, onScreen);
  const list = useRef<HTMLDivElement>(null);
  const keys = useMemo(() => rows.map((row) => row.key), [rows]);
  const selection = useSelection(keys);
  const [previewing, setPreviewing] = useState<string | null>(null);
  const [dialog, setDialog] = useState<Open>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [mounting, setMounting] = useState(false);
  /** How far a change to several items has come. */
  const [done, setDone] = useState(0);
  const stopped = useRef(false);

  const chosen = rows.filter((row) => selection.picked.has(row.key));
  const chosenEntries = chosen.map((row) => row.entry);
  const only = chosen.length === 1 ? chosen[0]! : null;
  const segments = path.split("/").filter(Boolean);
  const title = segments.at(-1) ?? account.displayName;
  const mount = mounts.of(account.id);
  const parts = isCombined(account) ? holdersOf(account, accounts) : null;
  /** The drives an item is on, which for a combined drive are some of its parts. */
  const placesOf = (entry: Entry) => parts?.filter((part) => entry.drives.includes(part.id)) ?? [account];
  const placesOfAll = (some: Entry[]) =>
    parts?.filter((part) => some.some((entry) => entry.drives.includes(part.id))) ?? [account];
  const itemOf = (entry: Entry): Item => {
    // Looked for in the whole folder, whatever the filter leaves on screen.
    const twins = (entries ?? []).filter((other) => other.name === entry.name && other.isDir === entry.isDir);
    // A shared name is picked by id, as a path would not say which one is meant.
    const id = twins.length > 1 ? entry.id : null;
    return { parent: path, name: entry.name, isDir: entry.isDir, drives: entry.drives, ...(id && { id }) };
  };
  const pairOf = (entry: Entry) => {
    const itemPath = joinPath(path, entry.name);
    return pairs.find(({ accountId, remotePath }) => {
      // A pair on one part says nothing about what is on another.
      if (account.members.includes(accountId) && !entry.drives.includes(accountId)) return false;
      return !remotePath || itemPath === remotePath || itemPath.startsWith(`${remotePath}/`);
    });
  };

  useEffect(() => {
    function keyDown(event: KeyboardEvent) {
      const typing = event.target instanceof HTMLInputElement && event.target.type !== "checkbox";
      if (typing || searching || document.querySelector("dialog[open]")) return;
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "a") {
        event.preventDefault();
        selection.all();
      } else if (event.key === "Escape") {
        selection.clear();
      }
    }
    window.addEventListener("keydown", keyDown);
    return () => window.removeEventListener("keydown", keyDown);
  });

  function pick(itemPath: string) {
    const index = rows.findIndex((row) => joinPath(path, row.entry.name) === itemPath);
    if (index < 0) return;
    selection.only(rows[index]!.key);
    paging.goTo(Math.floor(index / paging.size));
  }

  useEffect(() => {
    if (!entries || found?.accountId !== account.id) return;
    pick(found.path);
    found = null;
  }, [entries, account.id]);

  function showFound(entry: Entry) {
    setWanted("");
    if (folderOf(entry) === path) return pick(entry.path);
    found = { accountId: account.id, path: entry.path };
    onNavigate(folderOf(entry));
  }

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

  const download = (entry: Entry) =>
    attempt(async () => {
      if (entry.isDir) return downloadAll([entry]);
      const destination = await save({ defaultPath: entry.name });
      if (!destination) return;
      const { job, name } = await downloadFile(account.id, itemOf(entry), destination);
      transfers.add({ job, name, accountId: account.id, direction: "download" });
    });

  async function downloadAll(entries: Entry[]) {
    const what = entries.length === 1 ? entries[0]!.name : plural(entries.length, "item");
    const folder = await open({ directory: true, title: `Choose where to put ${what}` });
    if (folder) transfers.download(account.id, entries.map(itemOf), folder);
  }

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
    selection.only(key);
    paging.goTo(Math.floor(rows.findIndex((row) => row.key === key) / paging.size));
  }

  function act(action: Action) {
    if (!only) return;
    const { key, entry } = only;
    if (action === "open") openFolder(entry);
    else if (action === "preview") setPreviewing(key);
    else if (action === "download") void download(entry);
    else if (action === "browser") showInBrowser(entry);
    else if (action === "rename") setDialog({ dialog: action, entry });
    else setDialog({ dialog: action, entries: [entry] });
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
      onChanged();
    }
  }

  /** Changes every item, and leaves the dialog open on those that could not be. */
  async function changeAll(
    dialog: "move" | "trash",
    entries: Entry[],
    atOnce: number,
    work: (item: Item) => Promise<unknown>,
  ) {
    stopped.current = false;
    setDone(0);
    // Worked out up front, as the list may reload meanwhile.
    const items = entries.map((entry) => ({ entry, item: itemOf(entry) }));
    const { left, failure } = await runBatch(
      items,
      atOnce,
      ({ item }) => work(item),
      setDone,
      () => stopped.current,
    );
    onChanged();
    if (left.length === 0) return;
    if (entries.length === 1 && failure) throw failure.reason;
    setDialog({ dialog, entries: left.map(({ entry }) => entry) });
    const count = `${left.length} of ${plural(entries.length, "item")} not moved.`;
    throw failure ? `${count} ${displayName(failure.item.entry)}: ${failure.reason}` : count;
  }

  /** The parts of a dialog that changes `entries` which show how it is going. */
  const workOn = (entries: Entry[]) => ({
    onClose: () => setDialog(null),
    ...(entries.length > 1 && {
      busyLabel: `${done} of ${entries.length}`,
      onStop: () => {
        stopped.current = true;
      },
    }),
  });

  const sortBy = (by: SortKey) => {
    lastSort = { by, descending: sort.by === by && !sort.descending };
    setSort(lastSort);
    paging.goTo(0);
  };

  const turnTo = (page: number) => {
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
            {mounts.status && !mount && (
              <button onClick={() => setDialog({ dialog: "mount" })}>
                <Icon name="mount" />
                Mount
              </button>
            )}
            <button onClick={onTrash}>
              <Icon name="trash" />
              Trash
            </button>
            <button className="round" onClick={onChanged} disabled={loading} aria-label="Refresh" title="Refresh">
              <Icon name="refresh" />
            </button>
          </div>
        </div>

        <h1 className="browser-title">{title}</h1>
        <div className="accent-bar" />
        <p className="browser-meta">
          {/* At the top of a drive the title already names it. */}
          {segments.length > 0 && <DriveBadge account={account} />}
          <AccountEmail account={account} />
          <span className="muted">
            {entries ? `${plural(entries.length, "item")} · ` : ""}
            {free}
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
        {missing.length > 0 && (
          <div className="notice missing-notice" role="alert">
            <Icon name="warning" size={18} />
            <span>
              {missing.map(({ accountId, reason }) => (
                <span key={accountId} title={reason}>
                  <strong>{accounts.find((each) => each.id === accountId)?.displayName}</strong> did not answer, so its
                  files are not shown.{" "}
                </span>
              ))}
            </span>
            <button onClick={onChanged} disabled={loading}>Try again</button>
          </div>
        )}
        <div className="list-tools">
          <label className="filter">
            <Icon name="search" />
            <input
              type="search"
              value={wanted}
              onChange={(event) => {
                setWanted(event.target.value);
                selection.clear();
              }}
              placeholder="Search this drive"
              aria-label="Search this drive"
              spellCheck={false}
            />
          </label>
          {!searching && rows.length > 0 && (
            <>
              <span className="muted" role="status">
                {chosen.length > 0 && `${chosen.length} of ${rows.length} selected`}
              </span>
              {chosen.length > 0 && <button onClick={selection.clear}>Clear</button>}
              <button onClick={selection.all} disabled={chosen.length === rows.length}>
                <Icon name="selectAll" />
                Select all
              </button>
            </>
          )}
        </div>
        {searching && (
          <SearchResults account={account} accounts={accounts} wanted={wanted} revision={revision} onShow={showFound} />
        )}
        {!searching && !entries && !error && <Placeholder />}
        {!searching && entries?.length === 0 && (
          <div className="empty">
            <FolderIcon slot={account.colorSlot} size={72} />
            <strong>This folder is empty</strong>
          </div>
        )}
        {!searching && rows.length > 0 && (
          <div ref={list} className="file-list">
            <FileTable
              rows={paging.visible}
              total={rows.length}
              selection={selection}
              countOf={countOf}
              parts={parts}
              sort={sort}
              onSort={sortBy}
              takeFocus={takeFocus}
              onOpen={activate}
              onUp={segments.length > 0 ? () => onNavigate(segments.slice(0, -1).join("/")) : undefined}
            />
            <p className="muted file-foot">
              {countText(paging.start, paging.visible.length, rows.length)}
            </p>
            <Pager paging={{ ...paging, goTo: turnTo }} />
          </div>
        )}
      </div>

      {chosen.length > 1 ? (
        <SelectionPanel
          entries={chosenEntries}
          places={placesOfAll(chosenEntries)}
          onDownload={() => void attempt(() => downloadAll(chosenEntries.filter((entry) => !isNative(entry))))}
          onMove={() => setDialog({ dialog: "move", entries: chosenEntries })}
          onTrash={() => setDialog({ dialog: "trash", entries: chosenEntries })}
        />
      ) : (
        <SelectedPanel
          places={only ? placesOf(only.entry) : [account]}
          entry={only?.entry ?? null}
          folder={path}
          count={only ? countOf(only.entry.name) : undefined}
          syncedWith={only ? pairOf(only.entry)?.localPath : undefined}
          onAction={act}
        />
      )}

      {previewing && (
        <PreviewDialog
          accountOf={(entry) => placesOf(entry)[0] ?? account}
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
          parent={path}
          items={dialog.entries.map(itemOf)}
          // One at a time, as each may need the same missing folder made first.
          onMove={(destination) =>
            changeAll("move", dialog.entries, 1, (item) => moveItem(account.id, item, destination))
          }
          {...workOn(dialog.entries)}
        />
      )}
      {dialog?.dialog === "trash" && (
        <TrashDialog
          entries={dialog.entries}
          places={placesOfAll(dialog.entries)}
          onSubmit={() =>
            changeAll("trash", dialog.entries, TRASH_AT_ONCE, (item) => trashItem(account.id, item))
          }
          {...workOn(dialog.entries)}
        />
      )}
    </section>
  );
}
