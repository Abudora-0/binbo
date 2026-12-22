import type { Account, Pair } from "../api/rclone";
import { isCombined } from "../drives";
import { formatSize, plural } from "../format";
import type { Theme } from "../theme";
import { freeText, usedPercent, type StorageMap } from "../useStorage";
import { driveStyle } from "./driveStyle";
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
          <Logo size={42} />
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
          {accounts.length > 0 && (
            <TotalSpace
              // A combined drive has no space of its own.
              accounts={accounts.filter((account) => !isCombined(account))}
              storage={storage}
              onOpen={() => onSection("drives")}
            />
          )}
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

interface TotalSpaceProps {
  accounts: Account[];
  storage: StorageMap;
  onOpen: () => void;
}

/** Free space across every drive, beside one file per drive filled as far as the drive is. */
function TotalSpace({ accounts, storage, onOpen }: TotalSpaceProps) {
  const known = accounts.flatMap((account) => {
    const state = storage[account.id];
    return typeof state === "object" && state.total && state.free !== null ? [state.free] : [];
  });
  const free = known.reduce((sum, bytes) => sum + bytes, 0);

  return (
    <button className="total" onClick={onOpen}>
      <span className="total-text">
        {known.length > 0 && <strong>{formatSize(free)} free</strong>}
        <span>
          {known.length > 0 ? "in " : ""}
          {plural(accounts.length, "drive")}
        </span>
      </span>
      <span className="total-files">
        {accounts.map((account) => {
          const used = usedPercent(storage[account.id]);
          return (
            <span
              key={account.id}
              className="total-file"
              style={driveStyle(account.colorSlot)}
              title={`${account.displayName}: ${freeText(storage[account.id])}`}
            >
              {/* A nearly empty drive still shows a sliver of its color. */}
              <span style={{ height: `${used}%`, minHeight: used > 0 ? 3 : 0 }} />
            </span>
          );
        })}
      </span>
    </button>
  );
}
