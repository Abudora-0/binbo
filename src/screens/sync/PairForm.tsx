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
import { canSyncTwoWay, combinedWith, hasService, serviceName } from "../../drives";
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
  { mode: "one_way_up", tag: "Default", note: "The drive follows this PC" },
  { mode: "one_way_down", tag: "Safe", note: "This PC follows the drive" },
  { mode: "two_way", tag: "Advanced", note: "Changes travel both ways" },
];

/** What becomes of a file, as short lines beside the plain sentence. */
const CONSEQUENCES: Record<Mode, [string, string][]> = {
  one_way_up: [
    ["Removed on this PC", "Cloud trash, once you confirm"],
    ["Edited in the drive", "Replaced"],
  ],
  one_way_down: [
    ["Removed in the drive", "Recycle Bin, once you confirm"],
    ["Edited on this PC", "Replaced"],
  ],
  two_way: [
    ["Removed on one side", "Trash on the other, once you confirm"],
    ["Edited on both sides", "Both kept, one renamed"],
  ],
};

const SCHEDULE_NOTES: Record<Mode, string> = {
  one_way_up: "While Binbo is running. Removals wait for you.",
  one_way_down: "While Binbo is running. Removing or replacing a file here waits for you.",
  two_way: "While Binbo is running. Removing or replacing a file waits for you.",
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
  // A drive that is part of a combined one is offered only if the pair has it already.
  const choices = accounts.filter((a) => a.id === initial.accountId || !combinedWith(a, accounts));
  const mode = settings.mode === "two_way" && !canSyncTwoWay(account) ? "one_way_up" : settings.mode;
  const hasGoogle = hasService(account, accounts, "gdrive");
  const sizeOnly = hasService(account, accounts, "mega");
  const twoWay = mode === "two_way";
  // Google files have no local copy that could be sent back.
  const skipGdocs = twoWay || settings.skipGdocs;
  const wanted = { ...settings, mode, accountId: account.id, remotePath, skipGdocs };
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
              {choices.map((a) => (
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
                  <span className="muted">{serviceName(a)} · {freeText(storage[a.id])}</span>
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
                  A folder name here starts or ends with a space. Use Browse to pick the exact folder.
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
                  disabled={direction.mode === "two_way" && !canSyncTwoWay(account)}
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
                  <span className="muted">
                    {direction.mode === "two_way" && !canSyncTwoWay(account)
                      ? `Not with ${account.provider === "mega" ? "MEGA" : "a combined drive"}`
                      : direction.note}
                  </span>
                </button>
              ))}
            </div>
            {sizeOnly && (
              <p className="notice direction-warning" role="note">
                <span>
                  <strong>MEGA keeps no edit times.</strong> A changed file is only noticed when its size changes too.
                </span>
              </p>
            )}
          </Step>

          <Step number={4} title="Options">
            {hasGoogle && (
              <div className="option">
                <div>
                  <strong>Skip Google Docs, Sheets and Slides</strong>
                  <p className="muted">{twoWay ? "Always, in two-way pairs" : skipGdocs ? "Left out of the sync" : "Synced as Office files"}</p>
                </div>
                <Switch
                  label="Skip Google Docs, Sheets and Slides"
                  on={skipGdocs}
                  disabled={twoWay}
                  onChange={(on) => set({ skipGdocs: on })}
                />
              </div>
            )}
            <div className="option">
              <strong>Ask before removing anything</strong>
              <span className="pill">Always on</span>
            </div>
            <div className="option">
              <div>
                <strong>Check for changes</strong>
                <p className="muted">
                  {settings.schedule === "manual" ? "Only when you ask" : SCHEDULE_NOTES[mode]}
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
            <dl className="facts">
              {CONSEQUENCES[mode].map(([what, then]) => (
                <div key={what}><dt>{what}</dt><dd>{then}</dd></div>
              ))}
              {hasGoogle && <div><dt>Google Docs and Sheets</dt><dd>{skipGdocs ? "Skipped" : "Saved as Office files"}</dd></div>}
              <div><dt>Checks</dt><dd>{SCHEDULE_LABELS[settings.schedule]}</dd></div>
            </dl>
          </section>
          {error && <p className="error" role="alert">{error}</p>}
          <button className="primary large" disabled={!complete || !ready} onClick={() => onPreview(wanted)}>
            Preview changes
          </button>
          <button className="large" disabled={!complete || saving} onClick={() => onSave(wanted)}>
            Save without syncing
          </button>
          <p className="helper-line">
            <Icon name="check" />
            Nothing syncs before your review
          </p>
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
          <p className="muted">For a new folder, type its name in the box.</p>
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
