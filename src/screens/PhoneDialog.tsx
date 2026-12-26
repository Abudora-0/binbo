import { useState } from "react";
import { phoneSetup, type Account, type PhoneSetup } from "../api/rclone";
import { Dialog } from "../components/Dialog";
import { FolderIcon } from "../components/FolderIcon";
import { isCombined, serviceName } from "../drives";

interface Props {
  accounts: Account[];
  onClose: () => void;
}

/** Hands drives to the phone: first the QR codes, then the code that opens them. */
export function PhoneDialog({ accounts, onClose }: Props) {
  // Combined drives follow on their own when all of their members go.
  const choices = accounts.filter((account) => !isCombined(account));
  const [chosen, setChosen] = useState(choices.map((account) => account.id));
  const [setup, setSetup] = useState<PhoneSetup | null>(null);
  const [shown, setShown] = useState(0);
  // The two are never on screen together, so one photo cannot take both.
  const [scanned, setScanned] = useState(false);

  const toggle = (id: number) =>
    setChosen(chosen.includes(id) ? chosen.filter((other) => other !== id) : [...chosen, id]);

  const next = async () => {
    if (!setup) setSetup(await phoneSetup(chosen));
    else setScanned(true);
  };

  return (
    <Dialog
      title="Add to phone"
      submitLabel={!setup ? "Show QR code" : !scanned ? "Phone has scanned it" : "Done"}
      cancelLabel={setup ? "Close" : "Cancel"}
      busyLabel="Locking…"
      // The QR codes go away for good, so not before the last one has been up.
      canSubmit={setup ? scanned || shown === setup.codes.length - 1 : chosen.length > 0}
      stays={!scanned}
      onSubmit={next}
      onClose={onClose}
    >
      {!setup && (
        <>
          <p>Your phone gets the sign-ins of these drives, so it reaches them with this PC off.</p>
          <div className="member-list" role="group" aria-label="Drives to send">
            {choices.map((account) => (
              <label key={account.id} className="check member">
                <input type="checkbox" checked={chosen.includes(account.id)} onChange={() => toggle(account.id)} />
                <FolderIcon slot={account.colorSlot} />
                <span>
                  <strong>{account.displayName}</strong>
                  <span className="muted">{serviceName(account)}</span>
                </span>
              </label>
            ))}
          </div>
        </>
      )}
      {setup && !scanned && (
        <>
          <p>In Binbo on your phone, tap Add from PC and scan this.</p>
          <QrCode {...setup.codes[shown]} />
          {setup.codes.length > 1 && (
            <div className="split">
              <button type="button" onClick={() => setShown(shown - 1)} disabled={shown === 0}>Previous</button>
              <strong>Code {shown + 1} of {setup.codes.length}</strong>
              <button type="button" onClick={() => setShown(shown + 1)} disabled={shown === setup.codes.length - 1}>
                Next code
              </button>
            </div>
          )}
        </>
      )}
      {setup && scanned && (
        <>
          <p>Type this on your phone.</p>
          <p className="phone-code">{setup.code.slice(0, 4)}-{setup.code.slice(4)}</p>
          <p className="muted">Anyone with a picture of the QR code and these letters can use your drives.</p>
        </>
      )}
    </Dialog>
  );
}

/** Black on white with a margin in either theme, as cameras read it that way. */
function QrCode({ size, path }: PhoneSetup["codes"][number]) {
  return (
    <svg className="qr" viewBox={`-4 -4 ${size + 8} ${size + 8}`} shapeRendering="crispEdges" role="img" aria-label="QR code">
      <rect x={-4} y={-4} width={size + 8} height={size + 8} fill="#fff" />
      <path d={path} fill="#000" />
    </svg>
  );
}
