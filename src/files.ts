import type { Entry, Item } from "./api/rclone";

export type Kind =
  | "folder"
  | "document"
  | "spreadsheet"
  | "slides"
  | "pdf"
  | "image"
  | "video"
  | "audio"
  | "archive"
  | "code"
  | "program"
  | "design"
  | "other";

const EXTENSIONS: Partial<Record<Kind, string[]>> = {
  document: ["doc", "docx", "odt", "rtf", "txt", "md", "log"],
  spreadsheet: ["xls", "xlsx", "ods", "csv", "tsv"],
  slides: ["ppt", "pptx", "odp"],
  pdf: ["pdf"],
  image: ["jpg", "jpeg", "png", "gif", "webp", "bmp", "svg", "heic", "tif", "tiff"],
  video: ["mp4", "m4v", "mkv", "mov", "avi", "webm", "wmv"],
  audio: ["mp3", "wav", "m4a", "flac", "aac", "ogg", "opus"],
  archive: ["zip", "rar", "7z", "tar", "gz", "bz2", "xz"],
  code: [
    "js", "jsx", "ts", "tsx", "py", "rs", "go", "java", "c", "cpp", "h", "cs", "php", "rb", "html", "css",
    "json", "xml", "yml", "yaml", "toml", "ini", "sh", "ps1", "bat", "sql",
  ],
  program: ["exe", "msi", "apk", "iso", "dmg"],
  design: ["fig", "psd", "ai", "sketch", "xd"],
};

export const KIND_LABELS: Record<Kind, string> = {
  folder: "Folder",
  document: "Document",
  spreadsheet: "Spreadsheet",
  slides: "Presentation",
  pdf: "PDF",
  image: "Image",
  video: "Video",
  audio: "Audio",
  archive: "Archive",
  code: "Code",
  program: "Program",
  design: "Design file",
  other: "File",
};

/** Google Docs, Sheets and Slides have no size of their own. */
export const isNative = (entry: Entry) => !entry.isDir && entry.size < 0;

/** Lower case and without the dot, empty when the name has none. */
export function extensionOf(name: string): string {
  const dot = name.lastIndexOf(".");
  return dot > 0 ? name.slice(dot + 1).toLowerCase() : "";
}

export function kindOfFile(name: string): Kind {
  const extension = extensionOf(name);
  const match = Object.entries(EXTENSIONS).find(([, list]) => list.includes(extension));
  return (match?.[0] as Kind | undefined) ?? "other";
}

export const kindOf = (entry: Entry): Kind => (entry.isDir ? "folder" : kindOfFile(entry.name));

/** "PNG image", "ZIP archive" and the like. */
export function typeLabel(entry: Entry): string {
  if (isNative(entry)) return "Google-native";
  const kind = kindOf(entry);
  const extension = entry.isDir ? "" : extensionOf(entry.name).toUpperCase();
  if (!extension || extension.length > 5 || kind === "pdf") return KIND_LABELS[kind];
  return `${extension} ${KIND_LABELS[kind].toLowerCase()}`;
}

export type PreviewType = "image" | "video" | "audio" | "pdf" | "text";

const PREVIEWS: Record<PreviewType, string[]> = {
  image: ["jpg", "jpeg", "png", "gif", "webp", "bmp"],
  video: ["mp4", "m4v", "webm", "mov", "mkv"],
  audio: ["mp3", "wav", "m4a", "flac", "aac", "ogg", "opus"],
  pdf: ["pdf"],
  text: ["txt", "md", "log", "csv", "tsv", ...EXTENSIONS.code!],
};

/** How Binbo can show a file itself, or null when it cannot. */
export function previewType(entry: Entry): PreviewType | null {
  if (entry.isDir || isNative(entry)) return null;
  const extension = extensionOf(entry.name);
  const match = Object.entries(PREVIEWS).find(([, list]) => list.includes(extension));
  return (match?.[0] as PreviewType | undefined) ?? null;
}

/** rclone lists a native file with the extension it would export to. Hide that. */
export function exportSuffix(entry: Entry): string {
  const dot = entry.name.lastIndexOf(".");
  return isNative(entry) && dot > 0 ? entry.name.slice(dot) : "";
}

export const displayName = (entry: Entry) => entry.name.slice(0, entry.name.length - exportSuffix(entry).length);

export type SortKey = "name" | "size" | "changed";

export interface Sort {
  by: SortKey;
  descending: boolean;
}

const byName = (a: Entry, b: Entry) => a.name.localeCompare(b.name, undefined, { numeric: true });

const COMPARE: Record<SortKey, (a: Entry, b: Entry) => number> = {
  name: byName,
  // Folders have no size of their own.
  size: (a, b) => (a.isDir ? 0 : a.size - b.size),
  changed: (a, b) => Date.parse(a.modTime) - Date.parse(b.modTime) || 0,
};

/** Folders always come first. */
export const sortEntries = (entries: Entry[], { by, descending }: Sort = { by: "name", descending: false }) =>
  [...entries].sort(
    (a, b) =>
      Number(b.isDir) - Number(a.isDir) || (descending ? -1 : 1) * COMPARE[by](a, b) || byName(a, b),
  );

export const joinPath = (parent: string, name: string) => (parent ? `${parent}/${name}` : name);

export const parentPath = (path: string) => path.slice(0, Math.max(path.lastIndexOf("/"), 0));

/**
 * What to hand the backend to change an item. `among` holds the folder's entries, and
 * may hold others too.
 */
export function itemOf(entry: Entry, parent: string, among: Entry[]): Item {
  const twins = among.filter((other) => other.path === entry.path && other.isDir === entry.isDir);
  // A shared name is picked by id, as a path would not say which one is meant.
  const id = twins.length > 1 ? entry.id : null;
  return { parent, name: entry.name, isDir: entry.isDir, drives: entry.drives, ...(id && { id }) };
}
