import { useState, type CSSProperties, type FormEvent } from "react";
import { saveGoogleClient, type GoogleClient } from "../api/rclone";
import { GoogleGuide } from "./GoogleGuide";

interface Props {
  client: GoogleClient;
  onSaved: () => void;
  /** Shown once the client is saved: whether an account has signed in with it. */
  status?: string;
  id?: string;
  style?: CSSProperties;
}

export function GoogleConnection({ client, onSaved, status, id, style }: Props) {
  const configured = client.clientId !== null && client.hasSecret;
  const [editing, setEditing] = useState(false);
  const [clientId, setClientId] = useState(client.clientId ?? "");
  const [secret, setSecret] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  async function save(event: FormEvent) {
    event.preventDefault();
    setSaving(true);
    try {
      await saveGoogleClient(clientId, secret || null);
      setSecret("");
      setError(null);
      setEditing(false);
      onSaved();
    } catch (reason) {
      setError(String(reason));
    } finally {
      setSaving(false);
    }
  }

  return (
    <section className="panel" id={id} style={style}>
      <div className="split">
        <h2>Google connection</h2>
        <div className="toolbar">
          {configured && status && <span className="pill">{status}</span>}
          {configured && !editing && <button onClick={() => setEditing(true)}>Change</button>}
        </div>
      </div>
      <p className="muted">
        Binbo signs in with your own Google app. Set it to “In production” so sign-ins do not expire after 7 days.
      </p>

      {configured && !editing ? (
        <p className="stack path">{client.clientId}</p>
      ) : (
        <form onSubmit={save}>
          <div className="form-row">
            <label className="field">
              <span className="eyebrow">Client ID</span>
              <input value={clientId} onChange={(e) => setClientId(e.target.value)} autoComplete="off" spellCheck={false} />
            </label>
            <label className="field">
              <span className="eyebrow">Client secret</span>
              <input
                type="password"
                value={secret}
                onChange={(e) => setSecret(e.target.value)}
                placeholder={client.hasSecret ? "Saved. Type to replace." : ""}
                autoComplete="off"
              />
            </label>
            <button className="primary" type="submit" disabled={saving}>Save</button>
            {configured && <button type="button" onClick={() => setEditing(false)}>Cancel</button>}
          </div>
          {configured && (
            <p className="muted stack">Drives you have added keep the old values until you reconnect them.</p>
          )}
          {error && <p className="error stack" role="alert">{error}</p>}
        </form>
      )}
      <GoogleGuide open={!configured} />
    </section>
  );
}
