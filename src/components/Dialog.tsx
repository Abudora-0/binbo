import { useEffect, useRef, useState, type FormEvent, type ReactNode } from "react";

/** What a dialog does, for those that pass it on. */
export interface DialogWork {
  /** The dialog closes when this resolves, and shows the error when it rejects. */
  onSubmit: () => Promise<unknown>;
  onClose: () => void;
  /** Shown on the button meanwhile, such as how far it has come. */
  busyLabel?: string;
  /** Lets the user end it early. */
  onStop?: () => void;
}

interface Props extends DialogWork {
  title: string;
  submitLabel: string;
  cancelLabel?: string;
  tone?: "primary" | "trash";
  canSubmit?: boolean;
  /** Keeps it open after a submit, for a next step. */
  stays?: boolean;
  children: ReactNode;
}

export function Dialog(props: Props) {
  const { title, submitLabel, cancelLabel = "Cancel", tone = "primary", canSubmit = true } = props;
  const { onSubmit, onClose, onStop, busyLabel = "Working…", children } = props;
  const ref = useRef<HTMLDialogElement>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const dialog = ref.current!;
    dialog.showModal();
    return () => dialog.close();
  }, []);

  async function submit(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setError(null);
    try {
      await onSubmit();
      if (props.stays) setBusy(false);
      else onClose();
    } catch (reason) {
      setError(String(reason));
      setBusy(false);
    }
  }

  return (
    <dialog
      ref={ref}
      className="dialog"
      onCancel={(event) => {
        event.preventDefault();
        if (!busy) onClose();
      }}
    >
      <form onSubmit={submit}>
        <h2>{title}</h2>
        <div className="stack">{children}</div>
        {error && <p className="error stack" role="alert">{error}</p>}
        <div className="dialog-buttons">
          {busy && onStop ? (
            <button type="button" onClick={onStop}>Stop</button>
          ) : (
            <button type="button" onClick={onClose} disabled={busy}>{cancelLabel}</button>
          )}
          <button type="submit" className={tone} disabled={busy || !canSubmit}>
            {busy ? busyLabel : submitLabel}
          </button>
        </div>
      </form>
    </dialog>
  );
}

interface NameProps {
  title: string;
  label: string;
  submitLabel: string;
  initial?: string;
  /** Shown after the field, for an ending the user cannot change. */
  suffix?: string;
  onSubmit: (name: string) => Promise<unknown>;
  onClose: () => void;
}

export function NameDialog({ title, label, submitLabel, initial = "", suffix, onSubmit, onClose }: NameProps) {
  const [name, setName] = useState(initial);
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => {
    // Runs after the dialog opens. Selects the name but not its extension.
    const frame = requestAnimationFrame(() => {
      const dot = initial.lastIndexOf(".");
      input.current?.focus();
      input.current?.setSelectionRange(0, dot > 0 ? dot : initial.length);
    });
    return () => cancelAnimationFrame(frame);
  }, [initial]);

  return (
    <Dialog
      title={title}
      submitLabel={submitLabel}
      canSubmit={name.trim() !== ""}
      onSubmit={() => onSubmit(name.trim())}
      onClose={onClose}
    >
      <label className="field">
        <span className="eyebrow">{label}</span>
        <input ref={input} value={name} onChange={(e) => setName(e.target.value)} spellCheck={false} />
      </label>
      {suffix && <p className="muted">Google keeps this as a {suffix} export.</p>}
    </Dialog>
  );
}
