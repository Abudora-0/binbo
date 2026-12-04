import { useCallback, useEffect, useState } from "react";
import { googleClient, listAccounts, type Account, type GoogleClient } from "./api/rclone";
import { DriveTabs } from "./components/DriveTabs";
import { EngineNotice } from "./components/EngineNotice";
import { Header } from "./components/Header";
import { Browser } from "./screens/browser/Browser";
import { DrivesScreen } from "./screens/DrivesScreen";
import { useTheme } from "./theme";
import { useEngine } from "./useEngine";
import { totalText, useStorage } from "./useStorage";
import { useTransfers } from "./useTransfers";

export function App() {
  const { theme, toggle } = useTheme();
  const engine = useEngine();
  const ready = engine.state === "ready";

  const [client, setClient] = useState<GoogleClient | null>(null);
  const [accounts, setAccounts] = useState<Account[] | null>(null);
  const [activeId, setActiveId] = useState<number | null>(null);
  const [managing, setManaging] = useState(false);
  const [paths, setPaths] = useState<Record<number, string>>({});
  const [revision, setRevision] = useState(0);
  const [error, setError] = useState<string | null>(null);

  const { storage, refresh } = useStorage(accounts ?? [], ready);
  const changed = useCallback(
    (accountId: number) => {
      setRevision((n) => n + 1);
      refresh(accountId);
    },
    [refresh],
  );
  const transfers = useTransfers((transfer) => {
    if (transfer.direction === "upload") changed(transfer.accountId);
  });

  const loadClient = useCallback(
    () => googleClient().then(setClient, (reason) => setError(String(reason))),
    [],
  );
  const loadAccounts = useCallback(
    () => listAccounts().then(setAccounts, (reason) => setError(String(reason))),
    [],
  );

  useEffect(() => {
    void loadClient();
    void loadAccounts();
  }, [loadClient, loadAccounts]);

  const active = accounts?.find((account) => account.id === activeId) ?? accounts?.[0];
  const showDrives = managing || !active;

  const openDrive = (id: number) => {
    setActiveId(id);
    setManaging(false);
  };

  return (
    <div className="app">
      <Header
        theme={theme}
        onToggleTheme={toggle}
        drives={active && accounts ? { label: totalText(accounts, storage), open: managing, onToggle: () => setManaging(!managing) } : null}
      />
      <EngineNotice status={engine} />
      {error && <p className="error" role="alert">{error}</p>}

      {accounts && client && showDrives && (
        <DrivesScreen
          accounts={accounts}
          storage={storage}
          client={client}
          ready={ready}
          onClientSaved={loadClient}
          onAccountsChanged={loadAccounts}
          onOpen={openDrive}
        />
      )}

      {accounts && active && !showDrives && (
        <div className="workspace">
          <DriveTabs accounts={accounts} activeId={active.id} storage={storage} onPick={setActiveId} />
          {ready ? (
            <Browser
              // A fresh screen per folder, so a selection never carries over.
              key={`${active.id}:${paths[active.id] ?? ""}`}
              account={active}
              path={paths[active.id] ?? ""}
              revision={revision}
              transfers={transfers}
              onNavigate={(path) => setPaths((current) => ({ ...current, [active.id]: path }))}
              onChanged={() => changed(active.id)}
            />
          ) : (
            <section className="panel browser">
              <p className="muted">Waiting for the sync engine…</p>
            </section>
          )}
        </div>
      )}
    </div>
  );
}
