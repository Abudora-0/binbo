import type { CSSProperties } from "react";
import type { Account } from "../api/rclone";

/** Points the generic drive variables at one account's color. */
export const driveStyle = (slot: Account["colorSlot"]) =>
  ({
    "--drive": `var(--drive-${slot})`,
    "--drive-tint": `var(--drive-${slot}-tint)`,
    "--drive-on": `var(--drive-${slot}-on)`,
    "--drive-icon": `var(--drive-${slot}-icon)`,
    "--bar": `var(--drive-${slot})`,
  }) as CSSProperties;
