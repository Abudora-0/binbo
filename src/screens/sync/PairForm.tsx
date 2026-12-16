import { open } from "@tauri-apps/plugin-dialog";
import { useState, type ReactNode } from "react";
import type { Account, Mode, PairSettings, Schedule } from "../../api/rclone";
import { Dialog } from "../../components/Dialog";
import { driveStyle } from "../../components/driveStyle";
import { AccountEmail } from "../../components/AccountEmail";
import { FolderIcon } from "../../components/FolderIcon";
import { Icon } from "../../components/Icon";
import { FolderPicker } from "../../components/FolderPicker";
import { PathText } from "../../components/PathText";
import { Switch } from "../../components/Switch";
import { freeText, type StorageMap } from "../../useStorage";
import { MODE_ARROWS, MODE_LABELS, remoteLabel, SCHEDULE_LABELS } from "./labels";

interface Props {
  title: string;
  accounts: Account[];
  storage: StorageMap;
  initial: PairSettings;
  ready: boolean;
  saving: boolean;
  error: string | null;
  onPreview: (settings: PairSettings) => void;
  onSave: (settings: PairSettings) => void;
  onBack: () => void;
}

const DIRECTIONS: { mode: Mode; tag: string; note: string }[] = [
  { mode: "one_way_up", tag: "Default", note: "The drive follows this PC." },
  { mode: "one_way_down", tag: "Safe", note: "This PC follows the drive." },
  { mode: "two_way", tag: "Advanced", note: "Changes travel both ways. Needs more care." },
];

const CONSEQUENCES: Record<Mode, string> = {
  one_way_up:
    "Files you remove here move to the Drive trash once you confirm. Changes made only in the drive folder are replaced.",
  one_way_down:
    "Files removed in Drive move to the Recycle Bin here once you confirm. Changes made only on this PC are replaced.",
  two_way:
    "If both sides change the same file, Binbo keeps both and renames one as a conflict copy. Removals wait for you to confirm, then go to the Drive trash or the Recycle Bin.",
};

const SCHEDULE_NOTES: Record<Mode, string> = {
  one_way_up: "New and changed files sync on their own while Binbo is running. Removals wait for your review.",
  one_way_down:
    "New files arrive on their own while Binbo is running. Removing or replacing a file here waits for your review.",
  two_way:
    "New files travel both ways on their own while Binbo is running. Removing or replacing a file on either side waits for your review.",
};

export function PairForm(props: Props) {
  const { title, accounts, storage, initial, ready, saving, error, onPreview, onSave, onBack } = props;
  const [settings, setSettings] = useState(initial);
  const [remote, setRemote] = useState(remoteLabel(initial.remotePath));
  const [picking, setPicking] = useState<string | null>(null);

  const account = accounts.find((a) => a.id === settings.accountId) ?? accounts[0]!;
  // Drive allows spaces at the ends of a name, so only the slashes are removed.
  const remotePath = remote.trim() === "" ? "" : remote.replace(/^\/+|\/+$/g, "");
  const edgeSpaces = remotePath.split("/").some((part) => part !== part.trim());
  const { mode } = settings;
  const twoWay = mode === "two_way";
  // Google files have no local copy that could be sent back.
  const skipGdocs = twoWay || settings.skipGdocs;
  const wanted = { ...settings, accountId: account.id, remotePath, skipGdocs };
  // Writing to a whole drive could move everything else in it to the trash.
  const needsFolder = mode !== "one_way_down";
  const complete = settings.localPath.trim() !== "" && (!needsFolder || remotePath !== "");
  const set = (change: Partial<PairSettings>) => setSettings({ ...settings, ...change });

  async function browseLocal() {
    const picked = await open({ directory: true, title: "Choose the folder on this PC" });
    if (picked) set({ localPath: picked });
  }

  const local = settings.localPath.trim() ? (
    <PathText path={settings.localPath.trim()} />
  ) : mode === "one_way_down" ? (
    "a folder"
  ) : (
    "A folder"
  );
  const there = remotePath ? (
    <>
      {account.displayName} <PathText path={remoteLabel(remotePath)} />
    </>
  ) : mode === "one_way_down" ? (
    <>All of {account.displayName}</>
  ) : (
    <>a folder in {account.displayName}</>
  );

  return (
    <div className="pair-form">
      <div className="screen-title">
        <button className="link" onClick={onBack}>Sync pairs</button>
        <span className="eyebrow">Keep a folder in step with a drive</span>
        <h1>{title}</h1>
      </div>

      <div className="columns">
        <div className="column-main">
          <Step number={1} title="Which drive?">
            <div className="choices" role="group" aria-label="Drive">
              {accounts.map((a) => (
                <button
                  key={a.id}
                  className="choice"
                  aria-pressed={a.id === account.id}
                  onClick={() => set({ accountId: a.id })}
                >
                  <span className="choice-title">
                    <FolderIcon slot={a.colorSlot} />
                    {a.displayName}
                  </span>
                  <AccountEmail account={a} />
                  <span className="muted">{freeText(storage[a.id])}</span>
                </button>
              ))}
            </div>
          </Step>

          <Step number={2} title="Which folders?">
            <div className="form-row">
              <div className="field">
                <label className="eyebrow" htmlFor="pair-local">On this PC</label>
                <div className="with-button">
                  <input
                    id="pair-local"
                    value={settings.localPath}
                    onChange={(e) => set({ localPath: e.target.value })}
                    placeholder="C:\Users\you\Documents\Thesis"
                    spellCheck={false}
                  />
                  <button onClick={browseLocal}>Browse</button>
                </div>
              </div>
              <div className="field">
                <label className="eyebrow" htmlFor="pair-remote">In {account.displayName}</label>
                <div className="with-button">
                  <input id="pair-remote" value={remote} onChange={(e) => setRemote(e.target.value)} spellCheck={false} />
                  <button onClick={() => setPicking(remotePath)} disabled={!ready}>Browse</button>
                </div>
              </div>
            </div>
            {edgeSpaces && (
              <p className="notice" role="note">
                <span>
                  A folder name here starts or ends with a space. Binbo keeps names exactly as typed, so this must
                  match the folder in the drive. Use Browse to pick it.
                </span>
              </p>
            )}
          </Step>

          <Step number={3} title="Which direction?">
            <div className="choices" role="group" aria-label="Direction">
              {DIRECTIONS.map((direction) => (
                <button
                  key={direction.mode}
                  className="choice direction"
                  aria-pressed={direction.mode === mode}
                  onClick={() => set({ mode: direction.mode })}
                >
                  <span className="split">
                    <span className="choice-title">{MODE_LABELS[direction.mode]}</span>
                    <span className="pill">{direction.tag}</span>
                  </span>
                  <span className="direction-art" aria-hidden="true">
                    <Icon name="computer" size={24} />
                    {MODE_ARROWS[direction.mode]}
                    <FolderIcon slot={account.colorSlot} />
                  </span>
                  <span className="muted">{direction.note}</span>
                </button>
              ))}
            </div>
            {twoWay && (
              <p className="notice direction-warning" role="note">
                <span>
                  <strong>Two-way is for careful use.</strong> When both sides change the same file, Binbo keeps both
                  and renames one as a conflict copy. Your first sync still starts as a dry run.
                </span>
              </p>
            )}
          </Step>

          <Step number={4} title="Options">
            <div className="option">
              <div>
                <strong>Skip Google Docs, Sheets and Slides</strong>
                <p className="muted">
                  {twoWay
                    ? "Two-way pairs always skip them, since there is no file that could be sent back."
                    : "They are not real files and use no storage. You still see them in the browser."}
                </p>
              </div>
              <Switch
                label="Skip Google Docs, Sheets and Slides"
                on={skipGdocs}
                disabled={twoWay}
                onChange={(on) => set({ skipGdocs: on })}
              />
            </div>
            <div className="option">
              <div>
                <strong>Ask before deleting anything</strong>
                <p className="muted">Removed files go to the Drive trash or the Recycle Bin, never deleted for good.</p>
              </div>
              <span className="pill">Always on</span>
            </div>
            <div className="option">
              <div>
                <strong>When to check for changes</strong>
                <p className="muted">
                  {settings.schedule === "manual" ? "Binbo syncs this pair only when you ask." : SCHEDULE_NOTES[mode]}
                </p>
              </div>
              <div className="chips" role="group" aria-label="Schedule">
                {(Object.keys(SCHEDULE_LABELS) as Schedule[]).map((schedule) => (
                  <button
                    key={schedule}
                    className="chip"
                    aria-pressed={settings.schedule === schedule}
                    onClick={() => set({ schedule })}
                  >
                    {SCHEDULE_LABELS[schedule]}
                  </button>
                ))}
              </div>
            </div>
          </Step>
        </div>

        <aside className="column-side">
          <section className="panel" style={driveStyle(account.colorSlot)}>
            <div className="eyebrow">In plain words</div>
            <p className="sentence">
              {mode === "one_way_up" && <>{local} on this PC is sent up to {there}.</>}
              {mode === "one_way_down" && <>{there} is copied down to {local} on this PC.</>}
              {twoWay && <>{local} on this PC and {there} are kept in step both ways.</>}
            </p>
            <p className="muted">{CONSEQUENCES[mode]}</p>
            <dl className="facts">
              <div><dt>Drive:</dt><dd>{account.displayName} · {freeText(storage[account.id])}</dd></div>
              <div><dt>Google Docs, Sheets and Slides:</dt><dd>{skipGdocs ? "Skipped" : "Exported as Office files"}</dd></div>
              <div><dt>Checks:</dt><dd>{SCHEDULE_LABELS[settings.schedule]}</dd></div>
            </dl>
          </section>
          {error && <p className="error" role="alert">{error}</p>}
          <button className="primary large" disabled={!complete || !ready} onClick={() => onPreview(wanted)}>
            Preview changes
          </button>
          <button className="large" disabled={!complete || saving} onClick={() => onSave(wanted)}>
            Save without syncing
          </button>
          <p className="muted">Nothing syncs until you have reviewed the dry run.</p>
        </aside>
      </div>

      {picking !== null && (
        <Dialog
          title="Folder in the drive"
          submitLabel="Use this folder"
          canSubmit={!needsFolder || picking !== ""}
          onSubmit={async () => setRemote(remoteLabel(picking))}
          onClose={() => setPicking(null)}
        >
          <div className="stack" style={driveStyle(account.colorSlot)}>
            <FolderPicker accountId={account.id} driveName={account.displayName} path={picking} onPath={setPicking} />
          </div>
          <p className="muted">For a new folder, type its name in the box instead.</p>
        </Dialog>
      )}
    </div>
  );
}

function Step({ number, title, children }: { number: number; title: string; children: ReactNode }) {
  return (
    <section className="panel step">
      <div className="step-title">
        <span>{number}</span>
        <h2>{title}</h2>
      </div>
      {children}
    </section>
  );
}
