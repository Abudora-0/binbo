import { useState, type FormEvent } from "react";
import { connectAccount, type Account } from "../api/rclone";
import { Icon } from "../components/Icon";
import type { SignIn } from "../useSignIn";
import { SignInWaiting } from "./SignInWaiting";

interface Props {
  disabled: boolean;
  signIn: SignIn;
  onAdded: (account: Account) => unknown;
}

export function AddAccount({ disabled, signIn, onAdded }: Props) {
  const [name, setName] = useState("");
  const waiting = signIn.pending?.target === null;
  const problem = signIn.failure?.target === null ? signIn.failure.message : null;

  async function add(event: FormEvent) {
    event.preventDefault();
    const added = await signIn.run(null, async () => onAdded(await connectAccount(name)));
    if (added) setName("");
  }

  return (
    <form onSubmit={add}>
      <div className="drive-title">
        <span className="add-mark">
          <Icon name="plus" size={22} />
        </span>
        <h2>Add a drive</h2>
      </div>
      <label className="field">
        <span className="eyebrow">Name it in Binbo</span>
        <input value={name} onChange={(e) => setName(e.target.value)} placeholder="Personal" maxLength={40} disabled={waiting} />
      </label>
      <button className="primary" type="submit" disabled={disabled || signIn.pending !== null || !name.trim()}>
        Sign in with Google
      </button>
      {waiting && <SignInWaiting link={signIn.link} />}
      {problem && <p className="error stack" role="alert">{problem}</p>}
    </form>
  );
}
