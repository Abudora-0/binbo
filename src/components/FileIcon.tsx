import type { Entry } from "../api/rclone";
import { extensionOf, isNative, kindOf, kindOfFile, type Kind } from "../files";

const SHEET = "M5 2h14l8 8v22a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2z";
const FOLD = "M19 2v6a2 2 0 0 0 2 2h6z";

/** Longer endings do not fit on the sheet. */
const LABEL_LENGTH = 4;

interface Props {
  kind: Kind;
  /** Printed on the sheet, so a JPG and a PNG can be told apart. */
  extension?: string;
  /** Google-native files are drawn hollow, as they only live in Drive. */
  hollow?: boolean;
  size?: number;
}

export function FileIcon({ kind, extension = "", hollow = false, size = 32 }: Props) {
  const height = (size * 36) / 30;
  if (kind === "folder") {
    // Inside a drive's part of the screen, folders take that drive's color.
    const fill = "var(--drive-icon, var(--file-folder))";
    return (
      <svg width={size} height={height} viewBox="0 0 30 36" aria-hidden="true">
        <path d="M2 9a2 2 0 0 1 2-2h8l3 3h11a2 2 0 0 1 2 2v16a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2z" style={{ fill }} />
        <path d="M2 15h26v12a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2z" fill="#fff" fillOpacity=".28" />
      </svg>
    );
  }

  const color = `var(--file-${kind})`;
  const ink = hollow ? color : `var(--file-${kind}-glyph)`;
  const label = !hollow && extension.length <= LABEL_LENGTH ? extension.toUpperCase() : "";
  const variant = extension === "rar" ? "rar" : kind;
  const sheet = extension === "rar" ? "var(--file-rar)" : color;

  return (
    <svg width={size} height={height} viewBox="0 0 30 36" aria-hidden="true">
      <path
        d={SHEET}
        style={hollow ? { fill: "var(--panel)", stroke: color } : { fill: sheet }}
        strokeWidth={hollow ? 1.8 : 0}
      />
      <path d={FOLD} style={{ fill: hollow ? color : "#fff" }} fillOpacity={hollow ? 0.35 : 0.45} />
      <g transform={label ? undefined : "translate(0 4)"}>
        <Glyph kind={variant} ink={extension === "rar" ? "#fff" : ink} />
      </g>
      {label && (
        <text
          x="15"
          y="30.5"
          textAnchor="middle"
          style={{ fill: extension === "rar" ? "#fff" : ink, font: `700 ${label.length > 3 ? 7.4 : 8.4}px var(--sans)` }}
        >
          {label}
        </text>
      )}
    </svg>
  );
}

export function EntryIcon({ entry, size }: { entry: Entry; size?: number }) {
  return <FileIcon kind={kindOf(entry)} extension={extensionOf(entry.name)} hollow={isNative(entry)} size={size} />;
}

/** For a bare path, as in a list of changes. */
export function PathIcon({ path }: { path: string }) {
  const name = path.slice(path.lastIndexOf("/") + 1);
  return <FileIcon kind={kindOfFile(name)} extension={extensionOf(name)} />;
}

/** Drawn between y 11 and 23, above the label. */
function Glyph({ kind, ink }: { kind: Kind | "rar"; ink: string }) {
  const line = { fill: "none", stroke: ink, strokeWidth: 1.8, strokeLinecap: "round", strokeLinejoin: "round" } as const;
  const solid = { fill: ink };
  switch (kind) {
    case "document":
      return <path d="M8 13h8M8 17.5h14M8 22h14" style={line} />;
    case "spreadsheet":
      return <path d="M8 12.5h14v10H8zM8 17.5h14M14 12.5v10" style={line} />;
    case "slides":
      return <path d="M8 12.5h14v8H8zM15 20.5v2.5M12 23h6" style={line} />;
    case "pdf":
      return <path d="M11 11.5h8v12l-4-3-4 3z" style={solid} />;
    case "image":
      return (
        <g style={solid}>
          <circle cx="11.5" cy="13.5" r="2" />
          <path d="M7 23l6-7 3.5 4 2.5-3 4 6z" />
        </g>
      );
    case "video":
      return <path d="M11 11.5l11 6-11 6z" style={solid} />;
    case "audio":
      return (
        <>
          <path d="M13 20.5v-8l8-1.5v8" style={line} />
          <circle cx="11" cy="20.8" r="2.3" style={solid} />
          <circle cx="19" cy="19.3" r="2.3" style={solid} />
        </>
      );
    case "archive":
      return (
        <>
          <path d="M15 4v11" style={{ ...line, strokeWidth: 2.6, strokeDasharray: "2.2 2.2", strokeLinecap: "butt" }} />
          <rect x="12" y="15.5" width="6" height="7.5" rx="1.6" style={solid} />
        </>
      );
    case "rar":
      return (
        <>
          <path d="M8 12h14v3H8z" fill="#7fc4f0" />
          <path d="M8 16h14v3H8z" fill="#8fdc9a" />
          <path d="M8 20h14v3H8z" fill="#f7c85c" />
          <path d="M13.5 11h3v13h-3z" style={solid} />
        </>
      );
    case "code":
      return <path d="M12 13l-4.5 4.5L12 22M18 13l4.5 4.5L18 22" style={line} />;
    case "program":
      return <path d="M8 12.5h14v10H8zM8 16h14" style={line} />;
    case "design":
      return (
        <g style={solid}>
          <circle cx="11.5" cy="14" r="2.8" />
          <circle cx="18.5" cy="14" r="2.8" />
          <circle cx="15" cy="20.5" r="2.8" />
        </g>
      );
    default:
      return null;
  }
}
