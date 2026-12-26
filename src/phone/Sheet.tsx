import { useEffect, useRef, type ReactNode } from "react";
import { Icon } from "../components/Icon";

interface Props {
  title: string;
  details: string;
  icon: ReactNode;
  onClose: () => void;
  children: ReactNode;
}

/** What can be done with one item, rising from the bottom of the screen. */
export function Sheet({ title, details, icon, onClose, children }: Props) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const dialog = ref.current!;
    dialog.showModal();
    // Otherwise the first button starts out focused.
    dialog.focus();
    return () => dialog.close();
  }, []);

  return (
    <dialog
      ref={ref}
      className="phone-sheet"
      tabIndex={-1}
      onCancel={(event) => {
        event.preventDefault();
        onClose();
      }}
      // A tap on the dimmed screen lands on the dialog itself.
      onClick={(event) => event.target === ref.current && onClose()}
    >
      <div>
        <header>
          {icon}
          <div>
            <h2>{title}</h2>
            <p className="muted">{details}</p>
          </div>
          <button className="phone-icon" aria-label="Close" onClick={onClose}>
            <Icon name="close" size={20} />
          </button>
        </header>
        <div className="phone-actions">{children}</div>
      </div>
    </dialog>
  );
}
