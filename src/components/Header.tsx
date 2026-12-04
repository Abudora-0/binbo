import type { Theme } from "../theme";
import { Logo } from "./Logo";

export type Section = "files" | "sync" | "drives";

const SECTIONS: [Section, string][] = [
  ["files", "Files"],
  ["sync", "Sync pairs"],
  ["drives", "Drives"],
];

interface Props {
  theme: Theme;
  onToggleTheme: () => void;
  /** Hidden until there is an account to work with. */
  nav: { summary: string; section: Section; onSection: (section: Section) => void } | null;
}

export function Header({ theme, onToggleTheme, nav }: Props) {
  const next = theme === "dark" ? "Light" : "Dark";
  return (
    <header className="header">
      <div className="brand">
        <Logo />
        <span>binbo</span>
      </div>
      {nav && (
        <div className="summary">
          <span className="muted">{nav.summary}</span>
          <nav aria-label="Sections">
            {SECTIONS.map(([section, label]) => (
              <button
                key={section}
                className="link"
                aria-current={nav.section === section ? "page" : undefined}
                onClick={() => nav.onSection(section)}
              >
                {label}
              </button>
            ))}
          </nav>
        </div>
      )}
      <button onClick={onToggleTheme} aria-label={`Switch to ${next.toLowerCase()} mode`}>
        {next}
      </button>
    </header>
  );
}
