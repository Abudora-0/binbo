import { getDocument, GlobalWorkerOptions, type PDFDocumentProxy } from "pdfjs-dist/legacy/build/pdf.mjs";
import worker from "pdfjs-dist/legacy/build/pdf.worker.min.mjs?url";
import { useEffect, useRef, useState } from "react";

GlobalWorkerOptions.workerSrc = worker;

/** Enough to stay sharp when pinched, without a page filling the phone's memory. */
const SHARPNESS = 1.5;
const WIDEST = 1600;

/** Android's WebView cannot show a PDF, so the pages are drawn here. */
export default function PdfView({ url }: { url: string }) {
  const [pdf, setPdf] = useState<PDFDocumentProxy | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const control = new AbortController();
    let close = () => {};
    async function open() {
      const response = await fetch(url, { signal: control.signal });
      if (!response.ok) throw new Error(await response.text());
      const data = await response.arrayBuffer();
      if (control.signal.aborted) return;
      const task = getDocument({ data, wasmUrl: "/pdfjs/wasm/", standardFontDataUrl: "/pdfjs/standard_fonts/" });
      close = () => void task.destroy();
      setPdf(await task.promise);
    }
    open().catch((reason: Error) => {
      if (control.signal.aborted) return;
      console.warn(reason);
      setError(
        reason.name === "PasswordException"
          ? "This PDF is locked with a password. Open it with another app."
          : "This PDF could not be shown. Check the connection, or open it with another app.",
      );
    });
    return () => {
      control.abort();
      close();
    };
  }, [url]);

  if (error) return <p className="preview-message" role="alert">{error}</p>;
  if (!pdf) return <p className="preview-message" role="status">Loading…</p>;
  return (
    <div className="phone-pdf">
      {Array.from({ length: pdf.numPages }, (_, index) => (
        <Page key={index} pdf={pdf} number={index + 1} />
      ))}
    </div>
  );
}

/** One page, drawn only while it is on screen or close to it. */
function Page({ pdf, number }: { pdf: PDFDocumentProxy; number: number }) {
  const ref = useRef<HTMLDivElement>(null);
  const [near, setNear] = useState(false);
  // A4 until the page itself has been read.
  const [shape, setShape] = useState(1 / Math.SQRT2);

  useEffect(() => {
    const observer = new IntersectionObserver(([seen]) => setNear(seen.isIntersecting), { rootMargin: "100% 0%" });
    observer.observe(ref.current!);
    return () => observer.disconnect();
  }, []);

  useEffect(() => {
    if (!near) return;
    const canvas = document.createElement("canvas");
    let live = true;
    let stop = () => {};
    async function draw() {
      const page = await pdf.getPage(number);
      if (!live) return;
      const full = page.getViewport({ scale: 1 });
      setShape(full.width / full.height);
      const width = Math.min(ref.current!.clientWidth * window.devicePixelRatio * SHARPNESS, WIDEST);
      const viewport = page.getViewport({ scale: width / full.width });
      canvas.width = viewport.width;
      canvas.height = viewport.height;
      ref.current!.append(canvas);
      const task = page.render({ canvas, viewport });
      stop = () => task.cancel();
      await task.promise;
    }
    // A page scrolled away from is cancelled, which also lands here.
    draw().catch((reason) => live && console.warn(reason));
    return () => {
      live = false;
      stop();
      canvas.width = 0;
      canvas.remove();
    };
  }, [near, pdf, number]);

  return <div ref={ref} style={{ aspectRatio: shape }} aria-label={`Page ${number}`} />;
}
