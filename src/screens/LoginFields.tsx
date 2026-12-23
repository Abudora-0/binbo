import { openSetupPage, type Login } from "../api/rclone";
import { SERVICES, type ServiceName } from "../drives";

export const NO_LOGIN: Login = { email: "", password: "", code: "" };

export const isFilled = ({ email, password }: Login) => email.trim() !== "" && password !== "";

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
