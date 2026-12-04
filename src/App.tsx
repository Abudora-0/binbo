import { useCallback, useEffect, useState } from "react";
import {
  googleClient,
  listAccounts,
  onNavigate,
  setPaused,
  type Account,
  type GoogleClient,
} from "./api/rclone";
import { DriveTabs } from "./components/DriveTabs";
import { EngineNotice } from "./components/EngineNotice";
import { Header, type Section } from "./components/Header";
import { Browser } from "./screens/browser/Browser";
import { DrivesScreen } from "./screens/DrivesScreen";
import { SettingsScreen } from "./screens/settings/SettingsScreen";
import { SyncScreen } from "./screens/sync/SyncScreen";
import { useTheme } from "./theme";
import { useDesktop } from "./useDesktop";
import { useEngine } from "./useEngine";
import { useMounts } from "./useMounts";
import { usePairs } from "./usePairs";
import { usePreferences } from "./usePreferences";
import { totalText, useStorage } from "./useStorage";
import { useSubscription } from "./useSubscription";
import { useTransfers } from "./useTransfers";

export function App() {
  const settings = usePreferences();
  const theme = useTheme(settings.preferences?.theme);
  const desktop = useDesktop();
  const engine = useEngine();
  const ready = engine.state === "ready";

  const [client, setClient] = useState<GoogleClient | null>(null);
  const [accounts, setAccounts] = useState<Account[] | null>(null);
  const [activeId, setActiveId] = useState<number | null>(null);
  const [section, setSection] = useState<Section>("files");
  const [syncVisit, setSyncVisit] = useState(0);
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
  const sync = usePairs(changed);
  const mounts = useMounts(ready);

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
  const shown: Section = active || section === "settings" ? section : "drives";

  const openDrive = (id: number) => {
    setActiveId(id);
    setSection("files");
  };
  const openSection = (next: Section) => {
    setSection(next);
    // "Sync pairs" in the header leads back to the list, even from a form or review.
    if (next === "sync") setSyncVisit((n) => n + 1);
  };
  useSubscription(onNavigate, (next) => openSection(next as Section));
  const resume = () => void setPaused(false).catch((reason) => setError(String(reason)));

  return (
    <div className="app">
      <Header
        theme={theme}
        onToggleTheme={() => void settings.change({ theme: theme === "dark" ? "light" : "dark" })}
        section={shown}
        onSection={openSection}
        summary={active && accounts ? totalText(accounts, storage) : null}
      />
      <EngineNotice status={engine} />
      {error && <p className="error" role="alert">{error}</p>}

      {accounts && client && shown === "drives" && (
        <DrivesScreen
          accounts={accounts}
          storage={storage}
          client={client}
          ready={ready}
          onClientSaved={loadClient}
          onAccountsChanged={() => Promise.all([loadAccounts(), sync.reload(), mounts.reload()])}
          onOpen={openDrive}
        />
      )}

      {accounts && active && shown === "sync" && (
        <SyncScreen
          key={syncVisit}
          accounts={accounts}
          storage={storage}
          pairs={sync.pairs}
          loadError={sync.error}
          ready={ready}
          paused={desktop.paused}
          onResume={resume}
          onPairsChanged={sync.reload}
        />
      )}

      {accounts && client && settings.preferences && shown === "settings" && (
        <SettingsScreen
          preferences={settings.preferences}
          error={settings.error}
          onChange={(changes) => void settings.change(changes)}
          client={client}
          connected={accounts.length > 0}
          onClientSaved={loadClient}
          engine={engine}
          shortcut={desktop.shortcut}
          mounts={mounts.status}
        />
      )}

      {accounts && active && shown === "files" && (
        <div className="workspace">
          <DriveTabs
            accounts={accounts}
            activeId={active.id}
            storage={storage}
            mounts={mounts.status}
            onPick={setActiveId}
          />
          {ready ? (
            <Browser
              // A fresh screen per folder, so a selection never carries over.
              key={`${active.id}:${paths[active.id] ?? ""}`}
              account={active}
              path={paths[active.id] ?? ""}
              revision={revision}
              transfers={transfers}
              pairs={sync.pairs?.filter((pair) => pair.accountId === active.id) ?? []}
              mounts={mounts}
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
