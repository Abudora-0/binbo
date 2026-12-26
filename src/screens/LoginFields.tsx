import { openSetupPage, type Account, type Login } from "../api/rclone";
import { SERVICES, type ServiceName } from "../drives";

export const NO_LOGIN: Login = { email: "", password: "", code: "", bucket: "" };

export const isFilled = (service: ServiceName, { email, password, bucket }: Login) =>
  email.trim() !== "" && password !== "" && (service !== "backblaze" || bucket.trim() !== "");

/** What signing a drive in again starts from: the part of its sign-in that Binbo knows. */
export const loginFor = ({ provider, email }: Account): Login => ({
  ...NO_LOGIN,
  // A Backblaze drive is labelled with its bucket rather than an email.
  [provider === "backblaze" ? "bucket" : "email"]: email ?? "",
});

interface Props {
  service: ServiceName;
  login: Login;
  disabled?: boolean;
  onChange: (login: Login) => void;
}

/** For the services without a sign-in page for apps, whose details are typed here. */
export function LoginFields({ service, login, disabled, onChange }: Props) {
  const { name, typed } = SERVICES[service];
  const appPassword = typed === "app password";
  if (typed === "application key") {
    return <KeyFields login={login} disabled={disabled} onChange={onChange} />;
  }
  return (
    <>
      <label className="field">
        <span className="eyebrow">{name} email</span>
        <input
          type="email"
          value={login.email}
          onChange={(e) => onChange({ ...login, email: e.target.value })}
          autoComplete="off"
          spellCheck={false}
          disabled={disabled}
        />
      </label>
      <label className="field">
        <span className="eyebrow">{name} {appPassword ? "app password" : "password"}</span>
        <input
          type="password"
          value={login.password}
          onChange={(e) => onChange({ ...login, password: e.target.value })}
          autoComplete="off"
          disabled={disabled}
        />
      </label>
      {appPassword ? (
        <p className="muted login-help">
          Not your normal password. Sign in on the {name} website, name a new password Binbo, press Generate and paste it
          here.{" "}
          <button type="button" className="link" onClick={() => void openSetupPage("koofrPassword")}>
            Make an app password
          </button>
        </p>
      ) : (
        <label className="field">
          <span className="eyebrow">Two-step code · if you use one</span>
          <input
            value={login.code}
            onChange={(e) => onChange({ ...login, code: e.target.value })}
            inputMode="numeric"
            placeholder="123456"
            maxLength={8}
            autoComplete="off"
            disabled={disabled}
          />
        </label>
      )}
    </>
  );
}

/** Backblaze signs apps in with a key of their own, for one bucket or all of them. */
function KeyFields({ login, disabled, onChange }: Omit<Props, "service">) {
  const fields = [
    { field: "email", label: "Key ID", type: "text" },
    { field: "password", label: "Application key", type: "password" },
    { field: "bucket", label: "Bucket name", type: "text" },
  ] as const;
  return (
    <>
      {fields.map(({ field, label, type }) => (
        <label key={field} className="field">
          <span className="eyebrow">{label}</span>
          <input
            type={type}
            value={login[field]}
            onChange={(e) => onChange({ ...login, [field]: e.target.value })}
            autoComplete="off"
            spellCheck={false}
            disabled={disabled}
          />
        </label>
      ))}
      <p className="muted login-help">
        On the Backblaze website, make a private bucket, then an application key that can read and write it.{" "}
        <button type="button" className="link" onClick={() => void openSetupPage("backblazeKeys")}>
          Make an application key
        </button>
      </p>
    </>
  );
}
