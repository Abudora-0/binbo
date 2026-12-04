import { useEffect, useState, type FormEvent } from "react";
import { cancelSignIn, connectAccount, signInLink, type Account } from "../api/rclone";

interface Props {
  disabled: boolean;
  onAdded: (account: Account) => void;
}

export function AddAccount({ disabled, onAdded }: Props) {
  const [name, setName] = useState("");
  const [signingIn, setSigningIn] = useState(false);
  const [link, setLink] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!signingIn) return;
    const timer = setInterval(() => !document.hidden && void signInLink().then(setLink), 1000);
    return () => {
      clearInterval(timer);
      setLink(null);
    };
  }, [signingIn]);

  async function add(event: FormEvent) {
    event.preventDefault();
    setSigningIn(true);
    setError(null);
    try {
      onAdded(await connectAccount(name));
      setName("");
    } catch (reason) {
      setError(String(reason));
    } finally {
      setSigningIn(false);
    }
  }

  return (
    <form onSubmit={add}>
      <div className="form-row">
        <label className="field">
          <span className="eyebrow">New account name</span>
          <input value={name} onChange={(e) => setName(e.target.value)} placeholder="Personal" maxLength={40} disabled={signingIn} />
        </label>
        <button className="primary" type="submit" disabled={disabled || signingIn || !name.trim()}>
          Sign in with Google
        </button>
      </div>
      {signingIn && (
        <div className="stack" role="status">
          <p>Finish signing in using your browser.</p>
          {link && (
            <p className="muted">
              Browser did not open? Visit <span className="path">{link}</span>
            </p>
          )}
          <button type="button" onClick={() => cancelSignIn()}>Cancel sign-in</button>
        </div>
      )}
      {error && <p className="error stack" role="alert">{error}</p>}
    </form>
  );
}
