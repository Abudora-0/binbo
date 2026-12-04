import { useState, type FormEvent } from "react";
import { saveGoogleClient, type GoogleClient } from "../api/rclone";

export function GoogleConnection({ client, onSaved }: { client: GoogleClient; onSaved: () => void }) {
  const configured = client.clientId !== null && client.hasSecret;
  const [editing, setEditing] = useState(false);
  const [clientId, setClientId] = useState(client.clientId ?? "");
  const [secret, setSecret] = useState("");
  const [error, setError] = useState<string | null>(null);

  async function save(event: FormEvent) {
    event.preventDefault();
    try {
      await saveGoogleClient(clientId, secret || null);
      setSecret("");
      setError(null);
      setEditing(false);
      onSaved();
    } catch (reason) {
      setError(String(reason));
    }
  }

  return (
    <section className="panel">
      <div className="split">
        <h2>Google connection</h2>
        {configured && !editing && <button onClick={() => setEditing(true)}>Change</button>}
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
            <button className="primary" type="submit">Save</button>
            {configured && <button type="button" onClick={() => setEditing(false)}>Cancel</button>}
          </div>
          {error && <p className="error stack" role="alert">{error}</p>}
        </form>
      )}
    </section>
  );
}
