import { useState, type ReactNode } from "react";
import { openMountHelperPage, type EngineStatus, type GoogleClient, type MountStatus } from "../../api/rclone";
import { plural } from "../../format";

interface Props {
  client: GoogleClient;
  engine: EngineStatus;
  mounts: MountStatus | null;
  drives: number;
  onShowGoogle: () => void;
  onOpenDrives: () => void;
}

type State = "ready" | "todo" | "optional";

/** Everything Binbo needs on this PC, and what is still missing. */
export function SetupChecklist({ client, engine, mounts, drives, onShowGoogle, onOpenDrives }: Props) {
  const [problem, setProblem] = useState<string | null>(null);
  const configured = client.clientId !== null && client.hasSecret;
  const installWinFsp = () => void openMountHelperPage().catch((reason) => setProblem(String(reason)));

  return (
    <>
      <p className="muted stack">
        What a new PC needs before Binbo can work. You also need an internet connection and a web browser to sign in.
      </p>
      <ul className="checklist">
        <Item
          title="Windows 10 or 11 with WebView2"
          note="Draws this window. Windows 11 has it, and the installer adds it where it is missing."
          state="ready"
        />
        <Item
          title="Sync engine (rclone)"
          note={
            engine.state === "ready"
              ? `Comes inside Binbo, nothing to install. Version ${engine.version.replace(/^v/, "")} is running.`
              : "Comes inside Binbo, nothing to install. It is not running yet."
          }
          state={engine.state === "ready" ? "ready" : "todo"}
        />
        <Item
          title="Your own Google app"
          note={
            configured
              ? "Client ID and secret are saved."
              : "A client ID and secret from Google Cloud. Free, about 10 minutes, once."
          }
          state={configured ? "ready" : "todo"}
          action={!configured && <button onClick={onShowGoogle}>Show the steps</button>}
        />
        <Item
          title="A Google Drive account"
          note={drives > 0 ? `${plural(drives, "drive")} added.` : "Sign in once your Google app is saved."}
          state={drives > 0 ? "ready" : "todo"}
          action={drives === 0 && <button disabled={!configured} onClick={onOpenDrives}>Add a drive</button>}
        />
        {mounts && (
          <Item
            title="WinFsp"
            note={
              mounts.available
                ? "Installed, so drives can be mounted as letters."
                : "Only for mounting drives as letters in File Explorer. Restart Binbo after installing it."
            }
            state={mounts.available ? "ready" : "optional"}
            action={!mounts.available && <button onClick={installWinFsp}>Open download page</button>}
          />
        )}
      </ul>
      {problem && <p className="error stack" role="alert">{problem}</p>}
    </>
  );
}

const STATES: Record<State, [string, string]> = {
  ready: ["Ready", "pill"],
  todo: ["Needed", "pill tone-warn"],
  optional: ["Optional", "pill tone-plain"],
};

function Item({ title, note, state, action }: { title: string; note: string; state: State; action?: ReactNode }) {
  const [label, className] = STATES[state];
  return (
    <li className="option">
      <div>
        <strong>{title}</strong>
        <p className="muted">{note}</p>
      </div>
      <div className="toolbar">
        {action}
        <span className={className}>{label}</span>
      </div>
    </li>
  );
}
