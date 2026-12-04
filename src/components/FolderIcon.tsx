import type { Account } from "../api/rclone";

export function FolderIcon({ slot, size = 24 }: { slot: Account["colorSlot"]; size?: number }) {
  return (
    <svg width={size} height={(size * 26) / 30} viewBox="0 5 30 26" aria-hidden="true">
      <path d="M2 9a2 2 0 0 1 2-2h8l3 3h11a2 2 0 0 1 2 2v16a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2z" style={{ fill: `var(--drive-${slot}-icon)` }} />
      <path d="M2 15h26v12a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2z" fill="#fff" fillOpacity=".28" />
    </svg>
  );
}
