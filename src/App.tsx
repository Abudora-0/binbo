import { useCallback, useEffect, useState } from "react";
import { googleClient, listAccounts, type Account, type GoogleClient } from "./api/rclone";
import { EngineNotice } from "./components/EngineNotice";
import { FolderIcon } from "./components/FolderIcon";
import { Header } from "./components/Header";
import { AddAccount } from "./screens/AddAccount";
import { GoogleConnection } from "./screens/GoogleConnection";
import { RootListing } from "./screens/RootListing";
import { useTheme } from "./theme";
import { useEngine } from "./useEngine";

export function App() {
  const { theme, toggle } = useTheme();
  const engine = useEngine();
  const [client, setClient] = useState<GoogleClient | null>(null);
  const [accounts, setAccounts] = useState<Account[]>([]);
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);

  const loadClient = useCallback(() => {
    googleClient().then(setClient, (reason) => setError(String(reason)));
  }, []);

  useEffect(() => {
    loadClient();
    listAccounts().then(setAccounts, (reason) => setError(String(reason)));
  }, [loadClient]);

  const ready = engine.state === "ready";
  const selected = accounts.find((account) => account.id === selectedId) ?? accounts[0];

  return (
    <div className="app">
      <Header theme={theme} onToggleTheme={toggle} />
      <EngineNotice status={engine} />
      {error && <p className="error" role="alert">{error}</p>}

      {client && <GoogleConnection client={client} onSaved={loadClient} />}

      <section className="panel">
        <h2>Accounts</h2>
        {accounts.length > 0 && (
          <div className="accounts">
            {accounts.map((account) => (
              <button
                key={account.id}
                className="account"
                aria-pressed={account.id === selected?.id}
                onClick={() => setSelectedId(account.id)}
              >
                <FolderIcon slot={account.colorSlot} />
                {account.displayName}
              </button>
            ))}
          </div>
        )}
        <AddAccount
          disabled={!ready || !client?.hasSecret}
          onAdded={(account) => {
            setAccounts((current) => [...current, account]);
            setSelectedId(account.id);
          }}
        />
      </section>

      {ready && selected && <RootListing key={selected.id} account={selected} />}
    </div>
  );
}
