import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import {
  googleClient,
  listAccounts,
  offeredUpdate,
  onNavigate,
  onUpdateOffer,
  setPaused,
  type Account,
  type GoogleClient,
} from "./api/rclone";
import { DriveTabs } from "./components/DriveTabs";
import { EngineNotice } from "./components/EngineNotice";
import { Header, type Section } from "./components/Header";
import { UpdateDialog } from "./components/UpdateDialog";
import { Welcome } from "./components/Welcome";
import { shareFiles, topLevel } from "./drives";
import { Browser } from "./screens/browser/Browser";
import { TrashView } from "./screens/browser/TrashView";
import { forgetCounts } from "./screens/browser/useFolderCounts";
import { DrivesScreen } from "./screens/DrivesScreen";
import { SettingsScreen } from "./screens/settings/SettingsScreen";
import { SyncScreen } from "./screens/sync/SyncScreen";
import { useTheme } from "./theme";
import { useDesktop } from "./useDesktop";
import { useEmails } from "./useEmails";
import { useEngine } from "./useEngine";
import { useMounts } from "./useMounts";
import { usePairs } from "./usePairs";
import { usePreferences } from "./usePreferences";
import { useSignIn } from "./useSignIn";
import { freeText, useStorage } from "./useStorage";
import { useSubscription } from "./useSubscription";
import { useTransfers } from "./useTransfers";

const UPLOADED_MS = 1500;
const NONE: Account[] = [];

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
  const [welcomeAsked, setWelcomeAsked] = useState(false);
  const [update, setUpdate] = useState<string | null>(null);

  const { storage, problems, refresh } = useStorage(accounts ?? [], ready);
  const signIn = useSignIn();
  const known = useRef(NONE);
  known.current = accounts ?? NONE;
  const changed = useCallback(
    (accountId: number) => {
      // The same folder can be counted under a combined drive and under its parts.
      known.current.forEach((account) => forgetCounts(account.id));
      setRevision((n) => n + 1);
      refresh(accountId);
    },
    [refresh],
  );
  /** Drives to look at again. Doing it after each of many uploads would slow the rest down. */
  const uploaded = useRef(new Set<number>());
  const transfers = useTransfers(settings.preferences?.maxTransfers ?? 8, ({ direction, accountId }) => {
    if (direction !== "upload" || uploaded.current.has(accountId)) return;
    uploaded.current.add(accountId);
    setTimeout(() => {
      uploaded.current.delete(accountId);
      changed(accountId);
    }, UPLOADED_MS);
  });
  /** The drive whose trash is open instead of its files. */
  const [trashOf, setTrashOf] = useState<number | null>(null);
  const movedFolder = useRef(false);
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

  const load = useCallback(() => {
    setError(null);
    void loadClient();
    void loadAccounts();
  }, [loadClient, loadAccounts]);
  useEffect(load, [load]);
  useEmails(accounts ?? NONE, ready, loadAccounts);

  const active = accounts?.find((account) => account.id === activeId) ?? topLevel(accounts ?? NONE)[0];
  const shown: Section = active || section === "settings" ? section : "drives";

  const inTrash = active !== undefined && active.id === trashOf;
  const place =
    active && shown === "files" ? `${active.id}:${inTrash ? "trash" : `/${paths[active.id] ?? ""}`}` : shown;
  // A new screen starts at its top, wherever the last one was scrolled to.
  useLayoutEffect(() => {
    window.scrollTo(0, 0);
  }, [place, syncVisit]);

  const openDrive = (id: number) => {
    setTrashOf(null);
    setActiveId(id);
    setSection("files");
  };
  const accountsChanged = () => Promise.all([loadAccounts(), sync.reload(), mounts.reload()]);
  const added = async (account: Account) => {
    await accountsChanged();
    setActiveId(account.id);
    // Stays put if the user has moved on while signing in.
    setSection((current) => (current === "drives" ? "files" : current));
  };
  const reconnected = async (id: number) => {
    changed(id);
    await accountsChanged();
  };
  const openSection = (next: Section) => {
    setSection(next);
    // "Sync pairs" in the header leads back to the list, even from a form or review.
    if (next === "sync") setSyncVisit((n) => n + 1);
  };
  useSubscription(onNavigate, (next) => openSection(next as Section));
  // The check may have finished before this window was listening.
  useEffect(() => {
    void offeredUpdate().then(setUpdate, () => {});
  }, []);
  useSubscription(onUpdateOffer, setUpdate);
  const showWelcome = settings.preferences !== null && (welcomeAsked || !settings.preferences.welcomed);
  const closeWelcome = () => {
    setWelcomeAsked(false);
    if (!settings.preferences?.welcomed) void settings.change({ welcomed: true });
  };
  const resume = () => void setPaused(false).catch((reason) => setError(String(reason)));

  return (
    <div className="app">
      <Header
        theme={theme}
        onToggleTheme={() => void settings.change({ theme: theme === "dark" ? "light" : "dark" })}
        section={shown}
        onSection={openSection}
        accounts={accounts ?? []}
        storage={storage}
        pairs={sync.pairs ?? []}
      />
      <main className="page">
        <EngineNotice status={engine} />
        {error && (
          <div className="notice app-notice" role="alert">
            <span>{error}</span>
            <div className="toolbar">
              <button onClick={load}>Try again</button>
              <button onClick={() => setError(null)}>Dismiss</button>
            </div>
          </div>
        )}
        {(!accounts || !client) && !error && <p className="muted" role="status">Loading…</p>}
        {shown === "settings" && !settings.preferences && settings.error && (
          <div className="notice app-notice" role="alert">
            <span>{settings.error}</span>
            <button onClick={() => void settings.reload()}>Try again</button>
          </div>
        )}

        {accounts && client && shown === "drives" && (
          <DrivesScreen
            accounts={accounts}
            storage={storage}
            problems={problems}
            client={client}
            ready={ready}
            signIn={signIn}
            onClientSaved={loadClient}
            onAccountsChanged={accountsChanged}
            onAdded={added}
            onReconnected={reconnected}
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
            syncWithoutAsking={settings.preferences?.syncWithoutAsking ?? false}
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
            connected={accounts.some((account) => typeof storage[account.id] === "object")}
            drives={accounts}
            onOpenDrives={() => openSection("drives")}
            onClientSaved={loadClient}
            engine={engine}
            shortcut={desktop.shortcut}
            mounts={mounts.status}
            onShowWelcome={() => setWelcomeAsked(true)}
            onShowUpdate={setUpdate}
          />
        )}

        {accounts && active && shown === "files" && (
          <div className="workspace">
            <DriveTabs
              accounts={accounts}
              activeId={active.id}
              storage={storage}
              mounts={mounts.status}
              onPick={(id) => {
                setActiveId(id);
                setTrashOf(null);
              }}
            />
            {ready && inTrash ? (
              <TrashView
                key={place}
                account={active}
                accounts={accounts}
                onClose={() => setTrashOf(null)}
                onRestored={() => changed(active.id)}
              />
            ) : ready ? (
              <Browser
                // A fresh screen per folder, so a selection never carries over.
                key={place}
                account={active}
                accounts={accounts}
                free={freeText(storage[active.id])}
                path={paths[active.id] ?? ""}
                revision={revision}
                transfers={transfers}
                pairs={
                  sync.pairs?.filter((pair) =>
                    accounts.some((account) => account.id === pair.accountId && shareFiles(account, active)),
                  ) ?? []
                }
                mounts={mounts}
                takeFocus={movedFolder.current}
                onNavigate={(path) => {
                  movedFolder.current = true;
                  setPaths((current) => ({ ...current, [active.id]: path }));
                }}
                onChanged={() => changed(active.id)}
                onTrash={() => setTrashOf(active.id)}
              />
            ) : (
              <section className="panel browser">
                <p className="muted">Waiting for the sync engine…</p>
              </section>
            )}
          </div>
        )}
      </main>
      {showWelcome && accounts && client && (
        <Welcome
          accounts={accounts}
          pairs={sync.pairs ?? []}
          onGo={(next) => {
            closeWelcome();
            openSection(next);
          }}
          onClose={closeWelcome}
        />
      )}
      {update && !showWelcome && <UpdateDialog version={update} onClose={() => setUpdate(null)} />}
    </div>
  );
}
