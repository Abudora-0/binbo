import { cancelSignIn } from "../api/rclone";

export function SignInWaiting({ link }: { link: string | null }) {
  return (
    <div className="stack" role="status">
      <p>Finish signing in using your browser.</p>
      {link && (
        <p className="muted">
          Browser did not open? Visit <span className="path">{link}</span>
        </p>
      )}
      <button type="button" onClick={() => void cancelSignIn()}>Cancel sign-in</button>
    </div>
  );
}
