const SHEET = "M0 4a4 4 0 0 1 4-4H17L26 9V48a4 4 0 0 1-4 4H4a4 4 0 0 1-4-4Z";
const FOLD = "M17 0V6a3 3 0 0 0 3 3H26Z";
const LINES = "M6 18H20M6 24H20M6 30H14";

const FILES = [
  { transform: "translate(16 8) rotate(-9 13 50)", fill: "var(--logo-file-left)", lines: "var(--logo-file-left-lines)", linesOpacity: 0.85, foldOpacity: 0.5 },
  { transform: "translate(58 8) rotate(9 13 50)", fill: "var(--logo-file-right)", lines: "#1f3a8a", linesOpacity: 0.7, foldOpacity: 0.55 },
  { transform: "translate(37 2)", fill: "var(--logo-file-middle)", lines: "#2b2100", linesOpacity: 0.65, foldOpacity: 0.55 },
];

export function Logo({ size = 34 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 100 100" aria-hidden="true">
      {FILES.map((file) => (
        <g key={file.transform} transform={file.transform}>
          <path d={SHEET} style={{ fill: file.fill }} />
          <path d={FOLD} fill="#fff" fillOpacity={file.foldOpacity} />
          <path d={LINES} style={{ stroke: file.lines }} strokeOpacity={file.linesOpacity} strokeWidth="2.2" strokeLinecap="round" fill="none" />
        </g>
      ))}
      <rect x="12" y="46" width="76" height="46" rx="7" style={{ fill: "var(--logo-body)" }} />
      <rect x="8" y="40" width="84" height="12" rx="6" style={{ fill: "var(--logo-rim)" }} />
      <rect x="38" y="64" width="24" height="7" rx="3.5" fill="#fff" fillOpacity="0.9" />
    </svg>
  );
}
