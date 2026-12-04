import type { Theme } from "../theme";
import { Logo } from "./Logo";

interface Props {
  theme: Theme;
  onToggleTheme: () => void;
  /** Storage summary that doubles as the way into the drive manager and back. */
  drives: { label: string; open: boolean; onToggle: () => void } | null;
}

export function Header({ theme, onToggleTheme, drives }: Props) {
  const next = theme === "dark" ? "Light" : "Dark";
  return (
    <header className="header">
      <div className="brand">
        <Logo />
        <span>binbo</span>
      </div>
      {drives && (
        <div className="summary">
          <span className="muted">{drives.label}</span>
          <button className="link" onClick={drives.onToggle}>{drives.open ? "Back to files" : "Manage drives"}</button>
        </div>
      )}
      <button onClick={onToggleTheme} aria-label={`Switch to ${next.toLowerCase()} mode`}>
        {next}
      </button>
    </header>
  );
}
