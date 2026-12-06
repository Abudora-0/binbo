import { cancelSignIn } from "../api/rclone";

export function SignInWaiting({ link }: { link: string | null }) {
  return (
    <div className="stack" role="status">
      <p>Finish signing in to Google in the window that opens.</p>
      {link && (
        <p className="muted">
          No window? Paste this into your browser: <span className="path">{link}</span>
        </p>
      )}
      <button type="button" onClick={() => void cancelSignIn()}>Cancel sign-in</button>
    </div>
  );
}
