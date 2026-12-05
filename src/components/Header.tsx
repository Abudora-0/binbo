import type { Account, Pair } from "../api/rclone";
import { formatSize, plural } from "../format";
import type { Theme } from "../theme";
import type { StorageMap } from "../useStorage";
import { Icon } from "./Icon";
import { Logo } from "./Logo";

export type Section = "files" | "sync" | "drives" | "settings";

const SECTIONS = [
  ["files", "Files"],
  ["sync", "Sync pairs"],
  ["drives", "Drives"],
  ["settings", "Settings"],
] as const;

/** These need a drive to show anything. */
const NEEDS_DRIVE: Section[] = ["files", "sync"];

interface Props {
  theme: Theme;
  onToggleTheme: () => void;
  section: Section;
  onSection: (section: Section) => void;
  accounts: Account[];
  storage: StorageMap;
  pairs: Pair[];
}

export function Header({ theme, onToggleTheme, section, onSection, accounts, storage, pairs }: Props) {
  const next = theme === "dark" ? "light" : "dark";
  const sections = SECTIONS.filter(([name]) => accounts.length > 0 || !NEEDS_DRIVE.includes(name));
  return (
    <header className="navbar">
      <div className="navbar-inner">
        <div className="brand">
          <Logo />
          <span>binbo</span>
        </div>
        <nav className="nav" aria-label="Sections">
          {sections.map(([name, label]) => (
            <button key={name} aria-current={section === name ? "page" : undefined} onClick={() => onSection(name)}>
              <Icon name={name} />
              {label}
              {name === "sync" && <SyncBadge pairs={pairs} />}
            </button>
          ))}
        </nav>
        <div className="navbar-end">
          {accounts.length > 0 && <TotalSpace accounts={accounts} storage={storage} />}
          <button
            className="theme-toggle"
            onClick={onToggleTheme}
            aria-label={`Switch to ${next} mode`}
            title={`Switch to ${next} mode`}
          >
            <Icon name={next === "dark" ? "moon" : "sun"} size={18} />
          </button>
        </div>
      </div>
    </header>
  );
}

/** How many pairs want a look, or a dot while one is syncing. */
function SyncBadge({ pairs }: { pairs: Pair[] }) {
  const troubled = pairs.filter(
    ({ lastStatus, progress }) => !progress && (lastStatus === "review" || lastStatus === "failed" || lastStatus === "interrupted"),
  ).length;
  if (troubled > 0) {
    return (
      <span className="nav-count" title={`${plural(troubled, "pair")} to look at`}>
        {troubled}
      </span>
    );
  }
  return pairs.some((pair) => pair.progress) ? <span className="nav-busy" title="Syncing" /> : null;
}

/** Free space across every drive, with what each one has used in its own color. */
function TotalSpace({ accounts, storage }: { accounts: Account[]; storage: StorageMap }) {
  const known = accounts.flatMap((account) => {
    const state = storage[account.id];
    return typeof state === "object" && state.total && state.free !== null
      ? [{ account, total: state.total, free: state.free }]
      : [];
  });
  const capacity = known.reduce((sum, drive) => sum + drive.total, 0);
  const free = known.reduce((sum, drive) => sum + drive.free, 0);

  return (
    <div className="total">
      <span>
        {known.length > 0 && <strong>{formatSize(free)} free</strong>}
        <span> {known.length > 0 ? "in " : ""}{plural(accounts.length, "drive")}</span>
      </span>
      <span className="total-bar" aria-hidden="true">
        {known.map(({ account, total, free }) => (
          <span
            key={account.id}
            style={{ width: `${((total - free) / capacity) * 100}%`, background: `var(--drive-${account.colorSlot}-icon)` }}
          />
        ))}
      </span>
    </div>
  );
}
