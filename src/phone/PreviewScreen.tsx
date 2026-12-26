import { lazy, Suspense, useEffect } from "react";
import { previewUrl, type Account } from "../api/rclone";
import { Icon } from "../components/Icon";
import { itemOf, joinPath, previewType } from "../files";
import { formatSize } from "../format";
import { PreviewContent, SIZE_LIMITS } from "../screens/browser/PreviewDialog";
import { BackBar } from "./BackBar";
import type { Preview } from "./PhoneApp";
import type { Copies } from "./useCopies";
import { allowZoom } from "./zoom";

// Only loaded once a PDF is opened.
const PdfView = lazy(() => import("./PdfView"));

interface Props {
  account: Account;
  preview: Preview;
  copies: Copies;
  onBack: () => void;
}

/** One image, text file or PDF, shown without saving it on the phone. */
export function PreviewScreen({ account, preview, copies, onBack }: Props) {
  const { entry, parent, file } = preview;
  const type = previewType(entry)!;
  const tooBig = entry.size > (SIZE_LIMITS[type] ?? Infinity);
  // The listing already settled whether the name is shared.
  const item = { ...itemOf(entry, parent, [entry]), ...(file && { id: file }) };
  // A file picked by its id has to be read from the drive that holds it.
  const source = file ? (entry.drives[0] ?? account.id) : account.id;
  const path = joinPath(parent, entry.name);
  useEffect(() => {
    allowZoom(true);
    return () => allowZoom(false);
  }, []);

  return (
    <section className="phone-preview">
      <BackBar onBack={onBack}>
        <div className="phone-title">
          <h2>{entry.name}</h2>
          <p className="muted">{formatSize(entry.size)}</p>
        </div>
      </BackBar>
      <div className="phone-tools">
        <button onClick={() => void copies.fetch(account.id, item, "open")}>
          <Icon name="open" /> Open with
        </button>
        <button onClick={() => void copies.fetch(account.id, item, "save")}>
          <Icon name="download" /> Download
        </button>
      </div>
      <div className={`preview-stage is-${type}`}>
        {tooBig ? (
          <p className="preview-message">This file is too large to preview. Open it with another app.</p>
        ) : type === "pdf" ? (
          <Suspense fallback={<p className="preview-message" role="status">Loading…</p>}>
            <PdfView url={previewUrl(source, path, file)} />
          </Suspense>
        ) : (
          <PreviewContent accountId={source} path={path} file={file} name={entry.name} type={type} />
        )}
      </div>
    </section>
  );
}
