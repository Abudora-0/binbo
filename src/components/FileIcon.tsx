import type { Kind } from "../files";

const SHEET = "M5 2h14l8 8v22a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2z";
const FOLD = "M19 2v6a2 2 0 0 0 2 2h6z";

export function FileIcon({ kind }: { kind: Kind }) {
  const fill = { fill: `var(--file-${kind})` };
  const glyph = `var(--file-${kind}-glyph)`;
  return (
    <svg width="24" height="29" viewBox="0 0 30 36" aria-hidden="true">
      {kind === "folder" ? (
        <>
          <path d="M2 9a2 2 0 0 1 2-2h8l3 3h11a2 2 0 0 1 2 2v16a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2z" style={fill} />
          <path d="M2 15h26v12a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2z" fill="#fff" fillOpacity=".28" />
        </>
      ) : (
        <>
          <path d={SHEET} style={fill} />
          <path d={FOLD} fill="#fff" fillOpacity=".45" />
          <Glyph kind={kind} color={glyph} />
        </>
      )}
    </svg>
  );
}

function Glyph({ kind, color }: { kind: Kind; color: string }) {
  switch (kind) {
    case "document":
      return <path d="M8 17h14M8 22h14M8 27h9" style={{ stroke: color }} strokeWidth="2" strokeLinecap="round" fill="none" />;
    case "spreadsheet":
      return <path d="M8 17h14v11H8zM8 22.5h14M15 17v11" style={{ stroke: color }} strokeWidth="1.8" fill="none" />;
    case "pdf":
      return <path d="M10 16h10v13l-5-3.6L10 29z" style={{ fill: color }} />;
    case "archive":
      return (
        <>
          <path d="M15 13v10" style={{ stroke: color }} strokeWidth="2.4" strokeDasharray="2.4 2.4" fill="none" />
          <rect x="12" y="24" width="6" height="7" rx="1.5" style={{ fill: color }} />
        </>
      );
    case "video":
      return <path d="M11 16.5l11 6.5-11 6.5z" style={{ fill: color }} />;
    case "design":
      return (
        <g style={{ fill: color }}>
          <circle cx="11.5" cy="19" r="3" />
          <circle cx="18.5" cy="19" r="3" />
          <circle cx="15" cy="26" r="3" />
        </g>
      );
    default:
      return null;
  }
}
