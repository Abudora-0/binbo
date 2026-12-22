import type { Login } from "../api/rclone";

export const NO_LOGIN: Login = { email: "", password: "", code: "" };

export const isFilled = ({ email, password }: Login) => email.trim() !== "" && password !== "";

interface Props {
  login: Login;
  disabled?: boolean;
  onChange: (login: Login) => void;
}

/** MEGA has no sign-in page for apps, so its details are typed here. */
export function MegaFields({ login, disabled, onChange }: Props) {
  return (
    <>
      <label className="field">
        <span className="eyebrow">MEGA email</span>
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
        <span className="eyebrow">MEGA password</span>
        <input
          type="password"
          value={login.password}
          onChange={(e) => onChange({ ...login, password: e.target.value })}
          autoComplete="off"
          disabled={disabled}
        />
      </label>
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
    </>
  );
}
