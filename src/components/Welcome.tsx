import { useEffect, useRef } from "react";
import type { Account, GoogleClient, Pair } from "../api/rclone";
import { Icon } from "./Icon";
import { Logo } from "./Logo";
import type { Section } from "./Header";

interface Props {
  client: GoogleClient;
  accounts: Account[];
  pairs: Pair[];
  onGo: (section: Section) => void;
  onClose: () => void;
}

interface Step {
  title: string;
  note: string;
  done: boolean;
  /** Where the step is done, once the steps before it are. */
  go: Section;
  action: string;
}

/** A short first-run walk through setup. Each step ticks itself off once it is done. */
export function Welcome({ client, accounts, pairs, onGo, onClose }: Props) {
  const ref = useRef<HTMLDialogElement>(null);

  useEffect(() => {
    const dialog = ref.current!;
    dialog.showModal();
    return () => dialog.close();
  }, []);

  const steps: Step[] = [
    {
      title: "Save your own Google app",
      note: "Binbo signs in with a client ID and secret you create in Google Cloud. Free, about 10 minutes, once.",
      done: client.clientId !== null && client.hasSecret,
      go: "drives",
      action: "Show the steps",
    },
    {
      title: "Add a drive",
      note: "Sign in to each Google account you want. Each one gets its own color.",
      done: accounts.length > 0,
      go: "drives",
      action: "Add a drive",
    },
    {
      title: "Pair a folder",
      note: "Choose a folder on this PC, a folder in Drive, and which way changes go.",
      done: pairs.length > 0,
      go: "sync",
      action: "New pair",
    },
    {
      title: "Review the first sync",
      note: "Nothing syncs until you have seen a preview of every change. Removed files go to the trash, never gone for good.",
      done: pairs.some((pair) => pair.reviewedAt !== null),
      go: "sync",
      action: "Open sync pairs",
    },
  ];
  const next = steps.findIndex((step) => !step.done);

  return (
    <dialog
      ref={ref}
      className="dialog welcome"
      aria-labelledby="welcome-title"
      onCancel={(event) => {
        event.preventDefault();
        onClose();
      }}
    >
      <div className="welcome-head">
        <Logo size={56} />
        <div>
          <h2 id="welcome-title">Welcome to Binbo</h2>
          <p className="muted">All your Google Drives in one window. Four steps and you are set.</p>
        </div>
      </div>

      <ol className="welcome-steps">
        {steps.map((step, index) => (
          <li key={step.title} className={step.done ? "done" : index === next ? "current" : undefined}>
            <span className="welcome-mark" aria-hidden="true">
              {step.done ? <Icon name="check" size={16} /> : index + 1}
            </span>
            <div>
              <strong>
                {step.title}
                {step.done && <span className="visually-hidden"> (done)</span>}
              </strong>
              <p className="muted">{step.note}</p>
            </div>
            {index === next && (
              <button className="primary" onClick={() => onGo(step.go)}>
                {step.action}
              </button>
            )}
          </li>
        ))}
      </ol>

      <div className="dialog-buttons">
        <p className="muted welcome-later">You can open this again from Settings, About and help.</p>
        <button onClick={onClose}>{next === -1 ? "Done" : "Close"}</button>
      </div>
    </dialog>
  );
}
