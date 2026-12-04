import type { Theme } from "../theme";
import { Logo } from "./Logo";

export type Section = "files" | "sync" | "drives" | "settings";

const SECTIONS: [Section, string][] = [
  ["files", "Files"],
  ["sync", "Sync pairs"],
  ["drives", "Drives"],
  ["settings", "Settings"],
];

/** These need a drive to show anything. */
const NEEDS_DRIVE: Section[] = ["files", "sync"];

interface Props {
  theme: Theme;
  onToggleTheme: () => void;
  section: Section;
  onSection: (section: Section) => void;
  /** Null until there is an account to work with. */
  summary: string | null;
}

export function Header({ theme, onToggleTheme, section, onSection, summary }: Props) {
  const next = theme === "dark" ? "Light" : "Dark";
  return (
    <header className="header">
      <div className="brand">
        <Logo />
        <span>binbo</span>
      </div>
      <div className="summary">
        {summary && <span className="muted">{summary}</span>}
        <nav aria-label="Sections">
          {SECTIONS.filter(([name]) => summary !== null || !NEEDS_DRIVE.includes(name)).map(([name, label]) => (
            <button
              key={name}
              className="link"
              aria-current={section === name ? "page" : undefined}
              onClick={() => onSection(name)}
            >
              {label}
            </button>
          ))}
        </nav>
      </div>
      <button onClick={onToggleTheme} aria-label={`Switch to ${next.toLowerCase()} mode`}>
        {next}
      </button>
    </header>
  );
}
