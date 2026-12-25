import { useEffect, useRef } from "react";
import type { Account, Pair } from "../api/rclone";
import { Icon } from "./Icon";
import { Logo } from "./Logo";
import type { Section } from "./Header";

interface Props {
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
export function Welcome({ accounts, pairs, onGo, onClose }: Props) {
  const ref = useRef<HTMLDialogElement>(null);

  useEffect(() => {
    const dialog = ref.current!;
    dialog.showModal();
    return () => dialog.close();
  }, []);

  const steps: Step[] = [
    {
      title: "Add your drives",
      note: "Google Drive, MEGA, Koofr and Backblaze B2",
      done: accounts.length > 0,
      go: "drives",
      action: "Add a drive",
    },
    {
      title: "Pair a folder",
      note: "One on this PC, one in a drive",
      done: pairs.length > 0,
      go: "sync",
      action: "New pair",
    },
    {
      title: "Review the first sync",
      note: "See every change before it happens",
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
          <p className="muted">All your cloud drives in one window</p>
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
        <p className="muted welcome-later">Also in Settings, under About</p>
        <button onClick={onClose}>{next === -1 ? "Done" : "Close"}</button>
      </div>
    </dialog>
  );
}
