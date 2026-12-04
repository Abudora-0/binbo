import type { Theme } from "../theme";
import { Logo } from "./Logo";

export function Header({ theme, onToggleTheme }: { theme: Theme; onToggleTheme: () => void }) {
  const next = theme === "dark" ? "Light" : "Dark";
  return (
    <header className="header">
      <div className="brand">
        <Logo />
        <span>binbo</span>
      </div>
      <button onClick={onToggleTheme} aria-label={`Switch to ${next.toLowerCase()} mode`}>
        {next}
      </button>
    </header>
  );
}
