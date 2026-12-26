import type { ReactNode } from "react";
import { Icon } from "../components/Icon";

interface Props {
  onBack: () => void;
  disabled?: boolean;
  /** What the screen is called, and anything to act on it with. */
  children: ReactNode;
}

export function BackBar({ onBack, disabled, children }: Props) {
  return (
    <div className="phone-nav">
      <button className="phone-icon" aria-label="Back" onClick={onBack} disabled={disabled}>
        <Icon name="back" size={24} />
      </button>
      {children}
    </div>
  );
}
