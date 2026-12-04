import type { Entry } from "./api/rclone";

export type Kind = "folder" | "document" | "spreadsheet" | "pdf" | "archive" | "video" | "design" | "other";

const EXTENSIONS: Partial<Record<Kind, string[]>> = {
  document: ["doc", "docx", "odt", "rtf", "txt", "md"],
  spreadsheet: ["xls", "xlsx", "ods", "csv", "tsv"],
  pdf: ["pdf"],
  archive: ["zip", "rar", "7z", "tar", "gz"],
  video: ["mp4", "mkv", "mov", "avi", "webm"],
  design: ["fig"],
};

export const KIND_LABELS: Record<Kind, string> = {
  folder: "Folder",
  document: "Document",
  spreadsheet: "Spreadsheet",
  pdf: "PDF",
  archive: "Archive",
  video: "Video",
  design: "Design file",
  other: "File",
};

/** Google Docs, Sheets and Slides have no size of their own. */
export const isNative = (entry: Entry) => !entry.isDir && entry.size < 0;

const extensionOf = (name: string) => name.slice(name.lastIndexOf(".") + 1).toLowerCase();

export function kindOfFile(name: string): Kind {
  const extension = extensionOf(name);
  const match = Object.entries(EXTENSIONS).find(([, list]) => list.includes(extension));
  return (match?.[0] as Kind | undefined) ?? "other";
}

export const kindOf = (entry: Entry): Kind => (entry.isDir ? "folder" : kindOfFile(entry.name));

/** rclone lists a native file with the extension it would export to. Hide that. */
export function exportSuffix(entry: Entry): string {
  const dot = entry.name.lastIndexOf(".");
  return isNative(entry) && dot > 0 ? entry.name.slice(dot) : "";
}

export const displayName = (entry: Entry) => entry.name.slice(0, entry.name.length - exportSuffix(entry).length);

export const sortEntries = (entries: Entry[]) =>
  [...entries].sort(
    (a, b) => Number(b.isDir) - Number(a.isDir) || a.name.localeCompare(b.name, undefined, { numeric: true }),
  );

export const joinPath = (parent: string, name: string) => (parent ? `${parent}/${name}` : name);

export const parentPath = (path: string) => path.slice(0, Math.max(path.lastIndexOf("/"), 0));
