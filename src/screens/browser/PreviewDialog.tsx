import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { previewText, previewUrl, type Account, type Entry, type TextPreview } from "../../api/rclone";
import { DriveBadge } from "../../components/DriveBadge";
import { EntryIcon } from "../../components/FileIcon";
import { Icon } from "../../components/Icon";
import { joinPath, previewType, typeLabel, type PreviewType } from "../../files";
import { formatSize } from "../../format";

/** Images and PDFs are fetched whole before they show. Video and audio stream. */
export const SIZE_LIMITS: Partial<Record<PreviewType, number>> = {
  image: 40 * 1024 * 1024,
  pdf: 60 * 1024 * 1024,
};

interface Props {
  /** The drive a file is read from. */
  accountOf: (entry: Entry) => Account;
  folder: string;
  /** Everything in the folder, in the order listed. */
  rows: { key: string; entry: Entry }[];
  current: string;
  onShow: (key: string) => void;
  onDownload: (entry: Entry) => void;
  onClose: () => void;
}

export function PreviewDialog({ accountOf, folder, rows, current, onShow, onDownload, onClose }: Props) {
  const ref = useRef<HTMLDialogElement>(null);
  const files = rows.filter((row) => previewType(row.entry));
  const index = files.findIndex((row) => row.key === current);
  const entry = files[index]?.entry;

  useEffect(() => {
    const dialog = ref.current!;
    dialog.showModal();
    // Otherwise Download starts out focused, and a second Enter would press it.
    dialog.focus();
    return () => dialog.close();
  }, []);

  // Moving to another file can disable or remove whatever held the focus,
  // and the arrow keys then no longer reach the dialog.
  useEffect(() => {
    const dialog = ref.current;
    const held = document.activeElement;
    if (dialog && (!dialog.contains(held) || held?.matches(":disabled"))) dialog.focus();
  }, [current]);

  // The file may be gone after the folder is read again.
  useEffect(() => {
    if (!entry) onClose();
  }, [entry, onClose]);
  if (!entry) return null;

  const step = (by: number) => {
    const next = files[index + by];
    if (next) onShow(next.key);
  };

  function keyDown(event: KeyboardEvent) {
    // A player uses the arrows to seek.
    if (event.target instanceof HTMLMediaElement) return;
    if (event.key === "ArrowLeft") step(-1);
    else if (event.key === "ArrowRight") step(1);
  }

  const account = accountOf(entry);
  const type = previewType(entry)!;
  // One drive can hold two files with one name, so those are asked for by their id.
  const shared =
    rows.filter((row) => row.entry.name === entry.name && row.entry.drives[0] === entry.drives[0]).length > 1;
  const tooBig = entry.size > (SIZE_LIMITS[type] ?? Infinity);

  return (
    <dialog
      ref={ref}
      className="preview"
      tabIndex={-1}
      aria-label={`Preview of ${entry.name}`}
      onKeyDown={keyDown}
      onCancel={(event) => {
        event.preventDefault();
        onClose();
      }}
    >
      <header className="preview-head">
        <EntryIcon entry={entry} />
        <div className="preview-name">
          <h2 title={entry.name}>{entry.name}</h2>
          <p>
            <DriveBadge account={account} />
            <span className="muted">
              {typeLabel(entry)} · {formatSize(entry.size)}
            </span>
          </p>
        </div>
        <div className="toolbar">
          <button onClick={() => onDownload(entry)}>
            <Icon name="download" />
            Download
          </button>
          <button className="round" onClick={onClose} aria-label="Close preview" title="Close">
            <Icon name="close" />
          </button>
        </div>
      </header>

      <div className={`preview-stage is-${type}`}>
        {tooBig ? (
          <p className="preview-message">This file is too large to preview. Download it to open it.</p>
        ) : (
          <PreviewContent
            key={current}
            accountId={account.id}
            path={joinPath(folder, entry.name)}
            file={shared ? entry.id : null}
            name={entry.name}
            type={type}
          />
        )}
      </div>

      <footer className="preview-foot">
        <button onClick={() => step(-1)} disabled={index === 0}>
          <Icon name="previous" />
          Previous
        </button>
        <span className="muted" aria-live="polite">
          {index + 1} of {files.length}
        </span>
        <button onClick={() => step(1)} disabled={index === files.length - 1}>
          Next
          <Icon name="next" />
        </button>
      </footer>
    </dialog>
  );
}

interface ContentProps {
  accountId: number;
  path: string;
  /** The file id, when the path alone could mean more than one file. */
  file: string | null;
  name: string;
  type: PreviewType;
}

export function PreviewContent({ accountId, path, file, name, type }: ContentProps) {
  const [state, setState] = useState<"loading" | "shown" | "failed">("loading");
  if (type === "text") return <TextContent accountId={accountId} path={path} file={file} />;

  const url = previewUrl(accountId, path, file);
  const shown = () => setState("shown");
  const failed = () => setState("failed");
  if (state === "failed") {
    return (
      <p className="preview-message" role="alert">
        {type === "video" || type === "audio"
          ? "This file could not be played here. Download it to open it in another player."
          : "This file could not be shown. Check the connection, or download it."}
      </p>
    );
  }

  return (
    <>
      {state === "loading" && type !== "pdf" && <p className="preview-message" role="status">Loading…</p>}
      {type === "image" && <img src={url} alt={name} hidden={state === "loading"} onLoad={shown} onError={failed} />}
      {type === "video" && <video src={url} controls onLoadedMetadata={shown} onError={failed} />}
      {type === "audio" && <audio src={url} controls onLoadedMetadata={shown} onError={failed} />}
      {type === "pdf" && <iframe src={url} title={name} />}
    </>
  );
}

function TextContent({ accountId, path, file }: Pick<ContentProps, "accountId" | "path" | "file">) {
  const [result, setResult] = useState<TextPreview | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    previewText(accountId, path, file).then(setResult, (reason) => setError(String(reason)));
  }, [accountId, path, file]);

  if (error) return <p className="preview-message" role="alert">{error}</p>;
  if (!result) return <p className="preview-message" role="status">Loading…</p>;
  if (!result.text) return <p className="preview-message">This file is empty.</p>;
  return (
    <div className="preview-text">
      <pre tabIndex={0}>{result.text}</pre>
      {result.truncated && <p className="muted">Only the start of the file is shown.</p>}
    </div>
  );
}
