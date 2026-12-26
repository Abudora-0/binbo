import { useState, type FormEvent } from "react";
import { importDrives, scanPart, type ScannedPart } from "../api/rclone";
import { BackBar } from "./BackBar";

interface Props {
  onDone: () => Promise<unknown>;
  onBack: () => void;
}

/** Takes drives over from the PC: scan each QR code it shows, then type its code. */
export function AddFromPc({ onDone, onBack }: Props) {
  const [found, setFound] = useState<ScannedPart[]>([]);
  const [code, setCode] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const count = found[0]?.count;
  const complete = found.length === count;
  // The first of the PC's codes not scanned yet.
  let missing = 1;
  while (found.some((part) => part.index === missing)) missing++;

  const scan = async () => {
    setError(null);
    try {
      const part = await scanPart();
      if (!part) return;
      // A code from another run of "Add to phone" starts over.
      setFound((earlier) => [...earlier.filter((each) => each.id === part.id && each.index !== part.index), part]);
    } catch (reason) {
      setError(String(reason));
    }
  };

  async function add(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setError(null);
    try {
      await importDrives(found.map((part) => part.text), code);
      await onDone();
    } catch (reason) {
      setError(String(reason));
      setBusy(false);
    }
  }

  return (
    <section className="phone-add">
      <BackBar onBack={onBack} disabled={busy}>
        <div className="phone-title">
          <h1>Add from PC</h1>
        </div>
      </BackBar>
      {!complete ? (
        <>
          <p>In Binbo on your PC, choose Add to phone and show the QR code.</p>
          {count !== undefined && (
            <p role="status">
              <strong>Scanned {found.length} of {count}.</strong> Show code {missing} on the PC.
            </p>
          )}
          <button className="primary" onClick={scan}>{count === undefined ? "Scan QR code" : "Scan next code"}</button>
        </>
      ) : (
        <form onSubmit={add}>
          <label className="field">
            <span className="eyebrow">Code shown on your PC</span>
            <input
              className="phone-typed"
              value={code}
              onChange={(e) => setCode(e.target.value)}
              placeholder="XXXX-XXXX"
              maxLength={11}
              autoCapitalize="characters"
              autoComplete="off"
              autoCorrect="off"
              spellCheck={false}
              autoFocus
            />
          </label>
          <button type="submit" className="primary" disabled={busy || code.replace(/[^a-z0-9]/gi, "").length !== 8}>
            {busy ? "Adding…" : "Add drives"}
          </button>
          <button type="button" onClick={() => setFound([])} disabled={busy}>Scan again</button>
        </form>
      )}
      {error && <p className="error" role="alert">{error}</p>}
    </section>
  );
}
