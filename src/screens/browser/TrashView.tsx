import { useEffect, useMemo, useRef, useState } from "react";
import { listTrash, openTrashPage, restoreItem, type Account, type Entry, type Trash } from "../../api/rclone";
import { runBatch } from "../../batch";
import { DriveBadge } from "../../components/DriveBadge";
import { driveStyle } from "../../components/driveStyle";
import { EntryIcon } from "../../components/FileIcon";
import { FolderIcon } from "../../components/FolderIcon";
import { Icon } from "../../components/Icon";
import { holdersOf, isCombined, SERVICES, serviceName, type ServiceName } from "../../drives";
import { displayName, isNative, kindOf, sortEntries, typeLabel, type Sort } from "../../files";
import { formatChanged, formatSize, plural } from "../../format";
import { FileTable } from "./FileTable";
import { countText, Pager, usePaging } from "./paging";
import { Placeholder } from "./Placeholder";
import { useSelection } from "./useSelection";

const RESTORE_AT_ONCE = 4;

interface Props {
  account: Account;
  accounts: Account[];
  onClose: () => void;
  /** Something came out of the trash. */
  onRestored: () => void;
}

/** What was put in the trash, and the way back for it. Nothing here deletes for good. */
export function TrashView({ account, accounts, onClose, onRestored }: Props) {
  const [trash, setTrash] = useState<Trash | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [revision, setRevision] = useState(0);
  const [sort, setSort] = useState<Sort | null>(null);
  const [wanted, setWanted] = useState("");
  const [progress, setProgress] = useState<{ done: number; of: number } | null>(null);
  const live = useRef(true);

  useEffect(() => {
    live.current = true;
    return () => {
      live.current = false;
    };
  }, []);

  useEffect(() => {
    let current = true;
    setLoading(true);
    listTrash(account.id)
      .then(
        (found) => current && setTrash(found),
        (reason) => current && setProblem(String(reason)),
      )
      .finally(() => current && setLoading(false));
    return () => {
      current = false;
    };
  }, [account.id, revision]);

  const holders = holdersOf(account, accounts);
  const parts = isCombined(account) ? holders : null;
  const holderOf = (entry: Entry) => holders.find((holder) => holder.id === entry.drives[0]) ?? account;

  const rows = useMemo(() => {
    const words = wanted.trim().toLowerCase();
    const entries = trash?.entries ?? [];
    return (
      (sort ? sortEntries(entries, sort) : entries)
        // Koofr keeps every version of a file that was deleted more than once.
        .map((entry) => ({ key: `${entry.drives[0]}:${entry.id}:${entry.modTime}`, entry }))
        .filter(({ entry }) => displayName(entry).toLowerCase().includes(words))
    );
  }, [trash, sort, wanted]);
  const paging = usePaging(`trash:${account.id}`, rows);
  const keys = useMemo(() => rows.map((row) => row.key), [rows]);
  const selection = useSelection(keys);
  const chosen = rows.filter((row) => selection.picked.has(row.key)).map((row) => row.entry);
  const readable = holders.filter((holder) => !trash?.elsewhere.includes(holder.id));

  // Google does not say when something was trashed, only when it last changed.
  const names = new Set(readable.map(dateName));
  const dates = names.size === 1 ? [...names][0] : "Date";

  function reload() {
    setProblem(null);
    setMessage(null);
    setRevision((count) => count + 1);
  }

  async function restore(entries: Entry[]) {
    setProblem(null);
    setMessage(null);
    setProgress({ done: 0, of: entries.length });
    const { left, failure } = await runBatch(
      entries,
      RESTORE_AT_ONCE,
      (entry) => restoreItem(entry.drives[0]!, entry.id!),
      (done) => live.current && setProgress({ done, of: entries.length }),
      () => !live.current,
    );
    if (left.length < entries.length) onRestored();
    if (!live.current) return;
    setProgress(null);
    selection.clear();
    if (failure) {
      const count = entries.length > 1 ? `${left.length} of ${plural(entries.length, "item")} not restored. ` : "";
      setProblem(`${count}${displayName(failure.item)}: ${failure.reason}`);
    } else {
      setMessage(
        entries.length === 1
          ? `${displayName(entries[0]!)} is back where it was.`
          : `${plural(entries.length, "item")} are back where they were.`,
      );
    }
    setRevision((count) => count + 1);
  }

  const openPage = (holder: Account) => openTrashPage(holder.id).catch((reason) => setProblem(String(reason)));

  return (
    <section className="panel browser" style={driveStyle(account.colorSlot)}>
      <div className="browser-main">
        <div className="split">
          <nav className="crumbs" aria-label="Folder path">
            <span>
              <button className="link" onClick={onClose}>
                <FolderIcon slot={account.colorSlot} size={18} />
                {account.displayName}
              </button>
            </span>
            <span>
              <span aria-hidden="true">/</span>
              <button className="link" aria-current="page" onClick={reload}>Trash</button>
            </span>
          </nav>
          <div className="toolbar">
            <button onClick={onClose}>
              <Icon name="previous" />
              Back to files
            </button>
            <button className="round" onClick={reload} disabled={loading} aria-label="Refresh" title="Refresh">
              <Icon name="refresh" />
            </button>
          </div>
        </div>

        <h1 className="browser-title">Trash</h1>
        <div className="accent-bar" />
        <p className="browser-meta">
          <DriveBadge account={account} />
          <span className="muted">
            {[
              trash && readable.length > 0 && plural(trash.entries.length, "item"),
              // Two drives on one service say the same.
              ...new Set(readable.map(keptFor)),
            ].filter(Boolean).join(" · ")}
          </span>
        </p>

        {problem && <p className="error" role="alert">{problem}</p>}
        {message && <p className="trash-done" role="status"><Icon name="check" />{message}</p>}
        {trash?.missing.map(({ accountId, reason }) => (
          <div key={accountId} className="notice missing-notice" role="alert">
            <Icon name="warning" size={18} />
            <span>
              <strong>{accounts.find((each) => each.id === accountId)?.displayName}</strong>: {reason}
            </span>
            <button onClick={reload} disabled={loading}>Try again</button>
          </div>
        ))}
        {holders
          .filter((holder) => trash?.elsewhere.includes(holder.id))
          .map((holder) => (
            <div key={holder.id} className="trash-elsewhere">
              <DriveBadge account={holder} />
              <span>
                {holder.provider === "backblaze"
                  ? "Removed files stay hidden in the bucket, and still count as storage. Bring them back on the website."
                  : `Binbo cannot look into the ${serviceName(holder)} trash.`}
              </span>
              <button onClick={() => void openPage(holder)}>
                <Icon name="external" />
                Open {serviceName(holder)}
              </button>
            </div>
          ))}
        {trash?.partial && <p className="muted">There is more in this trash than Binbo can list.</p>}

        {!trash && loading && <Placeholder />}
        {trash && trash.entries.length > 0 && (
          <div className="list-tools">
            <label className="filter">
              <Icon name="search" />
              <input
                type="search"
                value={wanted}
                onChange={(event) => {
                  setWanted(event.target.value);
                  selection.clear();
                  paging.goTo(0);
                }}
                placeholder="Find in the trash"
                aria-label="Find in the trash"
                spellCheck={false}
              />
            </label>
            <span className="muted" role="status">
              {chosen.length > 0 && `${chosen.length} of ${rows.length} selected`}
            </span>
            {chosen.length > 0 && <button onClick={selection.clear}>Clear</button>}
            <button onClick={selection.all} disabled={chosen.length === rows.length}>
              <Icon name="selectAll" />
              Select all
            </button>
          </div>
        )}
        {trash && trash.entries.length > 0 && rows.length === 0 && <p className="muted no-match">No match here.</p>}
        {trash?.entries.length === 0 && trash.missing.length === 0 && readable.length > 0 && (
          <div className="empty">
            <Icon name="trash" size={44} />
            <strong>The trash is empty</strong>
          </div>
        )}
        {rows.length > 0 && (
          <div className="file-list">
            <FileTable
              rows={paging.visible}
              total={rows.length}
              selection={selection}
              countOf={() => undefined}
              parts={parts}
              sort={sort}
              dates={dates}
              onSort={(by) => {
                setSort({ by, descending: sort?.by === by && !sort.descending });
                paging.goTo(0);
              }}
              takeFocus
              onOpen={selection.only}
              onUp={onClose}
            />
            <p className="muted file-foot">{countText(paging.start, paging.visible.length, rows.length)}</p>
            <Pager paging={paging} />
          </div>
        )}
      </div>

      <aside className="selected" aria-label="Selection">
        <Chosen entries={chosen} holderOf={holderOf} />
        {chosen.length > 0 && (
          <div className="selected-actions">
            <button className="primary" disabled={progress !== null} onClick={() => void restore(chosen)}>
              <Icon name="restore" />
              {progress ? (progress.of > 1 ? `${progress.done} of ${progress.of}` : "Restoring…") : "Restore"}
            </button>
          </div>
        )}
      </aside>
    </section>
  );
}

function Chosen({ entries, holderOf }: { entries: Entry[]; holderOf: (entry: Entry) => Account }) {
  const first = entries[0];
  if (!first) {
    return (
      <div className="selected-card">
        <div className="selected-none">
          <Icon name="restore" size={34} />
          <p className="muted">Pick what you want back</p>
        </div>
      </div>
    );
  }
  const places = [...new Set(entries.map(holderOf))];
  const bytes = entries.reduce((sum, entry) => sum + Math.max(entry.size, 0), 0);
  const single = entries.length === 1;
  return (
    <div className="selected-card">
      <div className="selected-top">
        {single ? <EntryIcon entry={first} size={56} /> : <Icon name="selectAll" size={44} />}
        <div className="selected-name">{single ? displayName(first) : plural(entries.length, "item")}</div>
        {single && <span className={`pill kind-${kindOf(first)}`}>{typeLabel(first)}</span>}
      </div>
      <dl>
        <div>
          <dt>{places.length > 1 ? "Drives" : "Drive"}</dt>
          <dd className="places">
            {places.map((place) => (
              <span key={place.id}><DriveBadge account={place} /></span>
            ))}
          </dd>
        </div>
        {bytes > 0 && <div><dt>Size</dt><dd>{formatSize(bytes)}</dd></div>}
        {single && (
          <div>
            <dt>{dateName(holderOf(first))}</dt>
            <dd>{formatChanged(first.modTime)}</dd>
          </div>
        )}
        {single && first.isDir && <div><dt>Inside</dt><dd>Comes back with it</dd></div>}
        {single && isNative(first) && <div><dt>Opens in</dt><dd>Your browser, once restored</dd></div>}
      </dl>
    </div>
  );
}

const dateName = (holder: Account) => (holder.provider === "koofr" ? "Deleted" : "Changed");

function keptFor(holder: Account) {
  const { trashDays } = SERVICES[holder.provider as ServiceName];
  return trashDays ? `${serviceName(holder)} deletes these after ${trashDays} days` : null;
}
