import { useCallback, useEffect, useState } from "react";
import { listAccounts, type Account } from "../api/rclone";
import { EngineNotice } from "../components/EngineNotice";
import { Logo } from "../components/Logo";
import { useTheme } from "../theme";
import { useEngine } from "../useEngine";
import { useStorage } from "../useStorage";
import { DriveList } from "./DriveList";
import { Folder, type Place } from "./Folder";
import "./phone.css";

export function PhoneApp() {
  useTheme(undefined);
  const engine = useEngine();
  const ready = engine.state === "ready";
  const [accounts, setAccounts] = useState<Account[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const { storage, problems } = useStorage(accounts ?? [], ready);

  // Kept in the history, so the phone's back button walks up the folders.
  const [place, setPlace] = useState<Place | null>(history.state);
  useEffect(() => {
    const back = (event: PopStateEvent) => setPlace(event.state);
    window.addEventListener("popstate", back);
    return () => window.removeEventListener("popstate", back);
  }, []);
  const open = (next: Place) => {
    history.pushState(next, "");
    setPlace(next);
    window.scrollTo(0, 0);
  };

  const load = useCallback(() => {
    setError(null);
    listAccounts().then(setAccounts, (reason) => setError(String(reason)));
  }, []);
  useEffect(load, [load]);

  const account = accounts?.find((each) => each.id === place?.accountId);

  return (
    <div className="phone">
      <header className="phone-bar">
        <Logo size={30} />
        <span className="phone-wordmark">binbo</span>
      </header>
      <main className="phone-page">
        <EngineNotice status={engine} />
        {error && (
          <div className="notice" role="alert">
            <span>{error}</span>
            <button onClick={load}>Try again</button>
          </div>
        )}
        {account && place ? (
          ready && (
            <Folder
              key={`${account.id}/${place.path}`}
              account={account}
              path={place.path}
              onOpen={(path) => open({ accountId: account.id, path })}
              onBack={() => history.back()}
            />
          )
        ) : (
          accounts && (
            <DriveList
              accounts={accounts}
              storage={storage}
              problems={problems}
              onOpen={(accountId) => open({ accountId, path: "" })}
            />
          )
        )}
      </main>
    </div>
  );
}
