import { useState, type ReactNode } from "react";
import { openMountHelperPage, type Account, type EngineStatus, type GoogleClient, type MountStatus } from "../../api/rclone";
import { isCombined } from "../../drives";
import { plural } from "../../format";

interface Props {
  client: GoogleClient;
  engine: EngineStatus;
  mounts: MountStatus | null;
  drives: Account[];
  onShowGoogle: () => void;
  onOpenDrives: () => void;
}

type State = "ready" | "todo" | "optional";

/** Everything Binbo needs on this PC, and what is still missing. */
export function SetupChecklist({ client, engine, mounts, drives, onShowGoogle, onOpenDrives }: Props) {
  const [problem, setProblem] = useState<string | null>(null);
  const count = drives.filter((account) => !isCombined(account)).length;
  const configured = client.clientId !== null && client.hasSecret;
  const installWinFsp = () => void openMountHelperPage().catch((reason) => setProblem(String(reason)));

  return (
    <>
      <ul className="checklist">
        <Item
          title="Windows 10 or 11 with WebView2"
          note="Draws this window"
          state="ready"
        />
        <Item
          title="Sync engine (rclone)"
          note={
            engine.state === "ready"
              ? `Built in, updates itself · version ${engine.version.replace(/^v/, "")}`
              : "Built in · not running yet"
          }
          state={engine.state === "ready" ? "ready" : "todo"}
        />
        <Item
          title="A drive"
          note={count > 0 ? `${plural(count, "drive")} added` : "Google Drive, MEGA, Koofr or Backblaze B2"}
          state={count > 0 ? "ready" : "todo"}
          action={count === 0 && <button onClick={onOpenDrives}>Add a drive</button>}
        />
        <Item
          title="Your own Google app"
          note={configured ? "Client ID and secret are saved" : "Only for Google Drive · free, about 10 minutes"}
          state={configured ? "ready" : "optional"}
          action={!configured && <button onClick={onShowGoogle}>Show the steps</button>}
        />
        {mounts && (
          <Item
            title="WinFsp"
            note={
              mounts.available
                ? "Installed"
                : "Only to mount drives as letters · restart Binbo after installing"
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
