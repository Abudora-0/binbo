import { getVersion } from "@tauri-apps/api/app";
import { useEffect, useState, type CSSProperties, type ReactNode } from "react";
import {
  checkForUpdate,
  diagnostics,
  openLogFolder,
  openMountHelperPage,
  openProjectPage,
  type Account,
  type EngineStatus,
  type GoogleClient,
  type MountStatus,
  type Preferences,
  type ThemeChoice,
} from "../../api/rclone";
import { Chips } from "../../components/Chips";
import { Icon } from "../../components/Icon";
import { Switch } from "../../components/Switch";
import { GoogleConnection } from "../GoogleConnection";
import { SetupChecklist } from "./SetupChecklist";

interface Props {
  preferences: Preferences;
  error: string | null;
  onChange: (changes: Partial<Preferences>) => void;
  client: GoogleClient;
  connected: boolean;
  drives: Account[];
  onOpenDrives: () => void;
  onClientSaved: () => void;
  engine: EngineStatus;
  shortcut: boolean;
  mounts: MountStatus | null;
  onShowWelcome: () => void;
  onShowUpdate: (version: string) => void;
}

/** Section markers in the side list, matched by the top edge of each card. */
const SECTIONS = [
  ["setup", "Setup checklist", "var(--drive-1-icon)"],
  ["google", "Google connection", "var(--drive-0-icon)"],
  ["safety", "Safety", "var(--drive-2-icon)"],
  ["syncing", "Syncing", "var(--drive-3-icon)"],
  ["speed", "Speed and limits", "var(--drive-1-icon)"],
  ["startup", "Startup and tray", "var(--drive-3-icon)"],
  ["mounts", "Mounting drives", "var(--drive-0-icon)"],
  ["look", "Appearance", "var(--drive-2-icon)"],
  ["about", "About and help", "var(--drive-1-icon)"],
] as const;

type SectionId = (typeof SECTIONS)[number][0];

const edge = (id: SectionId) => ({ "--bar": SECTIONS.find(([section]) => section === id)![2] }) as CSSProperties;

const REMOVAL_LIMITS: [number, string][] = [10, 20, 30].map((n) => [n, `${n}%`]);
const UPLOAD_LIMITS: [number, string][] = [[0, "No limit"], [1, "1 MB/s"], [5, "5 MB/s"], [10, "10 MB/s"]];
const THEMES: [ThemeChoice, string][] = [["system", "System"], ["light", "Light"], ["dark", "Dark"]];
const UPDATE_CHOICES: ["ask" | "auto", string][] = [["ask", "Ask me"], ["auto", "Update by itself"]];
const SYNC_NOW_CHOICES: ["ask" | "sync", string][] = [["ask", "Show changes first"], ["sync", "Sync right away"]];
const MAX_TRANSFERS = 16;
const DAY = 24 * 60;

/** Moves a time of day, going round at midnight. */
const shifted = (minutes: number, by: number) => (minutes + by + DAY) % DAY;

const clockTime = (minutes: number) =>
  new Date(2000, 0, 1, 0, minutes).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });

export function SettingsScreen(props: Props) {
  const { preferences, error, onChange, client, connected, onClientSaved, engine, shortcut, mounts } = props;
  const [current, setCurrent] = useState<SectionId>("setup");
  const { maxTransfers, keepInTray } = preferences;

  const show = (id: SectionId) => {
    setCurrent(id);
    document.getElementById(id)?.scrollIntoView({ behavior: "smooth", block: "start" });
  };

  return (
    <div className="settings">
      <div className="screen-title">
        <span className="eyebrow">Make Binbo yours</span>
        <h1>Settings</h1>
      </div>
      {error && <p className="error" role="alert">{error}</p>}

      <div className="columns">
        <nav className="settings-nav" aria-label="Settings sections">
          {SECTIONS.map(([id, label, color]) => (
            <button key={id} aria-current={current === id ? "true" : undefined} onClick={() => show(id)}>
              <span className="marker" style={{ background: color }} />
              {label}
            </button>
          ))}
        </nav>

        <div className="column-main">
          <Card id="setup" title="Setup checklist">
            <SetupChecklist
              client={client}
              engine={engine}
              mounts={mounts}
              drives={props.drives}
              onShowGoogle={() => show("google")}
              onOpenDrives={props.onOpenDrives}
            />
          </Card>

          <GoogleConnection
            id="google"
            style={edge("google")}
            client={client}
            onSaved={onClientSaved}
            status={connected ? "Connected" : "Saved"}
          />

          <Card id="safety" title="Safety">
            <Row
              title="Pause when a sync would delete a lot"
              note="Binbo stops and asks above this share of a pair's files"
            >
              <Chips
                label="Mass-delete limit"
                value={preferences.massDeleteLimitPct}
                options={REMOVAL_LIMITS}
                onChange={(massDeleteLimitPct) => onChange({ massDeleteLimitPct })}
              />
            </Row>
            <Row title="Dry run before the first sync">
              <span className="pill">Always on</span>
            </Row>
            <Row title="Removed files go to the trash, never for good">
              <span className="pill">Always on</span>
            </Row>
          </Card>

          <Card id="syncing" title="Syncing">
            <Row title="Sync now" note="Removals always wait for you, either way">
              <Chips
                label="What Sync now does"
                value={preferences.syncWithoutAsking ? "sync" : "ask"}
                options={SYNC_NOW_CHOICES}
                onChange={(choice) => onChange({ syncWithoutAsking: choice === "sync" })}
              />
            </Row>
            <Row
              title="Sync once a day by itself"
              note="Binbo opens, syncs your folders and closes again. A missed time is caught up later."
            >
              <Switch
                label="Sync once a day by itself"
                on={preferences.dailyRun}
                onChange={(dailyRun) => onChange({ dailyRun })}
              />
            </Row>
            {preferences.dailyRun && (
              <Row title="At" note="It stays open only if something needs you">
                <div className="stepper">
                  <button aria-label="Half an hour earlier" onClick={() => onChange({ dailyRunAt: shifted(preferences.dailyRunAt, -30) })}>
                    −
                  </button>
                  <output className="time" aria-live="polite">{clockTime(preferences.dailyRunAt)}</output>
                  <button aria-label="Half an hour later" onClick={() => onChange({ dailyRunAt: shifted(preferences.dailyRunAt, 30) })}>
                    +
                  </button>
                </div>
              </Row>
            )}
          </Card>

          <Card id="speed" title="Speed and limits">
            <Row title="Files at the same time" note="Lower suits slow connections">
              <div className="stepper">
                <button
                  aria-label="Fewer files at once"
                  disabled={maxTransfers <= 1}
                  onClick={() => onChange({ maxTransfers: maxTransfers - 1 })}
                >
                  −
                </button>
                <output aria-live="polite">{maxTransfers}</output>
                <button
                  aria-label="More files at once"
                  disabled={maxTransfers >= MAX_TRANSFERS}
                  onClick={() => onChange({ maxTransfers: maxTransfers + 1 })}
                >
                  +
                </button>
              </div>
            </Row>
            <Row title="Upload speed limit">
              <Chips
                label="Upload speed limit"
                value={preferences.uploadLimitMb}
                options={UPLOAD_LIMITS}
                onChange={(uploadLimitMb) => onChange({ uploadLimitMb })}
              />
            </Row>
          </Card>

          <Card id="startup" title="Startup and tray">
            <Row title="Start Binbo with Windows" note="Opens quietly in the tray">
              <Switch
                label="Start Binbo with Windows"
                on={preferences.startWithWindows}
                onChange={(startWithWindows) => onChange({ startWithWindows })}
              />
            </Row>
            <Row
              title="Keep running in the tray"
              note={shortcut ? "Ctrl Alt B opens Binbo" : undefined}
            >
              <Switch label="Keep running in the tray" on={keepInTray} onChange={(on) => onChange({ keepInTray: on })} />
            </Row>
            <Row
              title="Closing the window hides it to the tray"
              note="Scheduled checks carry on"
            >
              <Switch
                label="Closing the window hides it to the tray"
                on={keepInTray && preferences.closeToTray}
                disabled={!keepInTray}
                onChange={(closeToTray) => onChange({ closeToTray })}
              />
            </Row>
            <Row title="Tell me when a sync needs review" note="Never for routine syncs">
              <Switch
                label="Tell me when a sync needs review"
                on={preferences.notifyOnReview}
                onChange={(notifyOnReview) => onChange({ notifyOnReview })}
              />
            </Row>
          </Card>

          <Mounting status={mounts} />

          <Card id="look" title="Appearance">
            <Row title="Theme">
              <Chips label="Theme" value={preferences.theme} options={THEMES} onChange={(theme) => onChange({ theme })} />
            </Row>
          </Card>

          <About
            engine={engine}
            autoUpdate={preferences.autoUpdate}
            onAutoUpdate={(autoUpdate) => onChange({ autoUpdate })}
            onShowUpdate={props.onShowUpdate}
            onShowWelcome={props.onShowWelcome}
          />
        </div>
      </div>
    </div>
  );
}

function Mounting({ status }: { status: MountStatus | null }) {
  const [problem, setProblem] = useState<string | null>(null);

  return (
    <Card id="mounts" title="Mounting drives">
      <p className="muted stack">Shows a drive as a letter in File Explorer.</p>
      {status && (
        <div className={status.available ? "helper-box" : "helper-box missing"} role="status">
          <div>
            <strong>{status.available ? "WinFsp is installed" : "WinFsp is not installed"}</strong>
            <p>
              {status.available
                ? "Choose Mount in the Files section"
                : "A free helper, needed only for this"}
            </p>
          </div>
          {!status.available && (
            <button className="primary" onClick={() => void openMountHelperPage().catch((reason) => setProblem(String(reason)))}>
              Open WinFsp download page
            </button>
          )}
        </div>
      )}
      {problem && <p className="error stack" role="alert">{problem}</p>}
    </Card>
  );
}

interface AboutProps {
  engine: EngineStatus;
  autoUpdate: boolean;
  onAutoUpdate: (autoUpdate: boolean) => void;
  onShowUpdate: (version: string) => void;
  onShowWelcome: () => void;
}

function About({ engine, autoUpdate, onAutoUpdate, onShowUpdate, onShowWelcome }: AboutProps) {
  const [version, setVersion] = useState("");
  const [message, setMessage] = useState<string | null>(null);
  const [update, setUpdate] = useState<"checking" | "current" | string | null>(null);

  useEffect(() => {
    void getVersion().then(setVersion);
  }, []);

  async function run(action: () => Promise<unknown>, done: string | null) {
    try {
      await action();
      setMessage(done);
    } catch (reason) {
      setMessage(String(reason));
    }
  }

  async function check() {
    setUpdate("checking");
    setMessage(null);
    try {
      setUpdate((await checkForUpdate()) ?? "current");
    } catch (reason) {
      setUpdate(null);
      setMessage(String(reason));
    }
  }

  return (
    <Card id="about" title="About and help">
      <p className="muted stack">
        Version {version}
        {engine.state === "ready" && ` · rclone ${engine.version.replace(/^v/, "")}`}
      </p>
      <p className="muted">
        rclone, the engine inside Binbo, stays current by itself. A new release is used once it is a week old and has
        passed a trial on this PC.
      </p>
      <Row title="When a new Binbo is out" note="Checked once a day">
        <Chips
          label="When a new Binbo is out"
          value={autoUpdate ? "auto" : "ask"}
          options={UPDATE_CHOICES}
          onChange={(choice) => onAutoUpdate(choice === "auto")}
        />
      </Row>
      <div className="toolbar stack-row">
        <button onClick={() => void check()} disabled={update === "checking"}>
          {update === "checking" ? "Checking…" : "Check for updates"}
        </button>
        <button onClick={onShowWelcome}>Show the welcome guide</button>
        <button onClick={() => void run(openLogFolder, null)}>Open log folder</button>
        <button
          onClick={() =>
            void run(async () => navigator.clipboard.writeText(await diagnostics()), "Diagnostics copied.")
          }
        >
          Copy diagnostics
        </button>
      </div>
      {update === "current" && <p className="muted stack" role="status">You have the newest version.</p>}
      {update !== null && update !== "checking" && update !== "current" && (
        <div className="helper-box" role="status">
          <div>
            <strong>Binbo {update} is out</strong>
            <p>Your drives, pairs and settings stay as they are.</p>
          </div>
          <button className="primary" onClick={() => onShowUpdate(update)}>
            Update now
          </button>
        </div>
      )}
      {message && <p className="muted stack" role="status">{message}</p>}
      <div className="support">
        <div>
          <strong>Enjoying Binbo?</strong>
          <p className="muted">Free, and made by one person</p>
        </div>
        <button onClick={() => void run(() => openProjectPage("support"), null)}>
          <Icon name="heart" />
          Support Binbo
        </button>
      </div>
      <p className="muted stack">
        Private: your files go only between this PC and your own drives. Updates come from GitHub and rclone.org.
      </p>
    </Card>
  );
}

function Card({ id, title, children }: { id: SectionId; title: string; children: ReactNode }) {
  return (
    <section className="panel" id={id} style={edge(id)}>
      <h2>{title}</h2>
      {children}
    </section>
  );
}

function Row({ title, note, children }: { title: string; note?: string; children: ReactNode }) {
  return (
    <div className="option">
      <div>
        <strong>{title}</strong>
        {note && <p className="muted">{note}</p>}
      </div>
      {children}
    </div>
  );
}
