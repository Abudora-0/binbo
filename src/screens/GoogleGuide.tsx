import { useEffect, useState, type ReactNode } from "react";
import { openSetupPage, type SetupPage } from "../api/rclone";
import { Icon } from "../components/Icon";

const SCOPE = "https://www.googleapis.com/auth/drive";
const SITE = "https://binbo-drive.vercel.app/";

/** How to make the Google app Binbo signs in with, for someone who never has. */
export function GoogleGuide({ open }: { open: boolean }) {
  const [message, setMessage] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const visit = (page: SetupPage) => void openSetupPage(page).catch((reason) => setMessage(String(reason)));
  const copy = () =>
    void navigator.clipboard.writeText(SCOPE).then(
      () => setCopied(true),
      (reason) => setMessage(String(reason)),
    );

  useEffect(() => {
    if (!copied) return;
    const timer = setTimeout(() => setCopied(false), 2000);
    return () => clearTimeout(timer);
  }, [copied]);

  return (
    <details className="guide" open={open}>
      <summary>How to get a client ID and secret</summary>
      <p className="muted">
        Free, about 10 minutes, and only once: one client works for all your Google accounts. Google renames menus now
        and then, so a label may differ a little.
      </p>
      <ol>
        <Step title="Make a project" page="project" visit={visit}>
          Sign in to Google Cloud with any account you own, name the project <b>Binbo</b> and create it. Keep it
          selected for the steps below.
        </Step>
        <Step title="Turn on the Drive API" page="driveApi" visit={visit}>
          Press <b>Enable</b>.
        </Step>
        <Step title="Set up the consent screen" page="consent" visit={visit}>
          Press <b>Get started</b>. App name <b>Binbo</b>, your own email, audience <b>External</b>.
        </Step>
        <Step title="Allow Drive access" page="scopes" visit={visit}>
          Under <b>Data Access</b>, choose <b>Add or remove scopes</b>, paste the scope below into the manual box, add it
          and save.
          <span className="guide-copy">
            <span className="path">{SCOPE}</span>
            <button type="button" onClick={copy} aria-live="polite">{copied ? "Copied" : "Copy"}</button>
          </span>
        </Step>
        <Step title="Publish the app" page="audience" visit={visit}>
          Press <b>Publish app</b> until the status reads <b>In production</b>, or sign-ins expire after 7 days. If the
          button is grey, fill in <b>Branding</b> first: home page <span className="path">{SITE}</span>, privacy policy{" "}
          <span className="path">{SITE}privacy.html</span>. You do not need to ask Google to verify it.
        </Step>
        <Step title="Create the client" page="clients" visit={visit}>
          Press <b>Create client</b>, type <b>Desktop app</b>. Copy the <b>Client ID</b> and <b>Client secret</b> straight
          away, paste them above and save.
        </Step>
        <Step title="Sign in">
          Add a drive in Binbo. When Google says it has not verified the app, choose <b>Advanced</b>, then{" "}
          <b>Go to Binbo</b>. It says that because the app is your own. Allow the Drive permission.
        </Step>
      </ol>
      {message && <p className="muted" role="status">{message}</p>}
    </details>
  );
}

interface StepProps {
  title: string;
  page?: SetupPage;
  visit?: (page: SetupPage) => void;
  children: ReactNode;
}

function Step({ title, page, visit, children }: StepProps) {
  return (
    <li>
      <div className="split">
        <strong>{title}</strong>
        {page && (
          <button type="button" onClick={() => visit?.(page)}>
            <Icon name="external" />
            Open page
          </button>
        )}
      </div>
      <p>{children}</p>
    </li>
  );
}
