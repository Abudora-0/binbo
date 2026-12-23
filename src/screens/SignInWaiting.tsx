import { cancelSignIn, type Provider } from "../api/rclone";
import { SERVICES } from "../drives";

export function SignInWaiting({ provider, link }: { provider: Provider; link: string | null }) {
  if (provider === "combined") return null;
  const { name, typed } = SERVICES[provider];
  if (typed) {
    return <p className="stack" role="status">Signing in to {name}…</p>;
  }
  return (
    <div className="stack" role="status">
      <p>Finish signing in to {name} in the window that opens.</p>
      {link && (
        <p className="muted">
          No window? Paste this into your browser: <span className="path">{link}</span>
        </p>
      )}
      <button type="button" onClick={() => void cancelSignIn()}>Cancel sign-in</button>
    </div>
  );
}
