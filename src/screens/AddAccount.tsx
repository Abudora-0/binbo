import { useState, type FormEvent } from "react";
import { connectAccount, openServicePage, type Account } from "../api/rclone";
import { Icon } from "../components/Icon";
import { SERVICE_NAMES, SERVICES, type ServiceName } from "../drives";
import type { SignIn } from "../useSignIn";
import { isFilled, LoginFields, NO_LOGIN } from "./LoginFields";
import { SignInWaiting } from "./SignInWaiting";

interface Props {
  service: ServiceName;
  /** Google drives need the user's own Google app first. */
  googleReady: boolean;
  disabled: boolean;
  signIn: SignIn;
  onService: (service: ServiceName) => void;
  onAdded: (account: Account) => unknown;
}

export function AddAccount({ service, googleReady, disabled, signIn, onService, onAdded }: Props) {
  const [name, setName] = useState("");
  const [login, setLogin] = useState(NO_LOGIN);
  const waiting = signIn.pending?.target === null;
  const problem = signIn.failure?.target === null ? signIn.failure.message : null;
  const typed = SERVICES[service].typed !== undefined;
  const complete = name.trim() !== "" && (!typed || isFilled(login)) && (service !== "gdrive" || googleReady);

  async function add(event: FormEvent) {
    event.preventDefault();
    const added = await signIn.run(null, service, async () =>
      onAdded(await connectAccount(name, service, typed ? login : null)),
    );
    // The code is good for one try only.
    setLogin(added ? NO_LOGIN : { ...login, code: "" });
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
      <div className="services" role="group" aria-label="Service">
        {SERVICE_NAMES.map((each) => (
          <button
            key={each}
            type="button"
            className="choice service"
            aria-pressed={each === service}
            disabled={waiting}
            onClick={() => {
              // A password typed for one service is not meant for another.
              if (each !== service) setLogin(NO_LOGIN);
              onService(each);
            }}
          >
            <strong>{SERVICES[each].name}</strong>
            <span className="muted">{SERVICES[each].freePlan} free</span>
          </button>
        ))}
      </div>
      <label className="field">
        <span className="eyebrow">Name it in Binbo</span>
        <input value={name} onChange={(e) => setName(e.target.value)} placeholder="Personal" maxLength={40} disabled={waiting} />
      </label>
      {typed && <LoginFields service={service} login={login} disabled={waiting} onChange={setLogin} />}
      <p className="service-notes">
        {SERVICES[service].limit && <span className="pill tone-plain">{SERVICES[service].limit}</span>}
        {service === "gdrive" && !googleReady && <span className="pill tone-warn">Set up Google below first</span>}
        <button type="button" className="link" onClick={() => void openServicePage(service)}>
          {SERVICES[service].name} website
        </button>
      </p>
      <button className="primary" type="submit" disabled={disabled || signIn.pending !== null || !complete}>
        Sign in to {SERVICES[service].name}
      </button>
      {waiting && <SignInWaiting provider={signIn.pending!.provider} link={signIn.link} />}
      {problem && <p className="error stack" role="alert">{problem}</p>}
    </form>
  );
}
