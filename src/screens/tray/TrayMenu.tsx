import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import {
  fitTray,
  hideTray,
  listAccounts,
  quit,
  setPaused,
  showMain,
  syncAll,
  type Account,
  type Pair,
} from "../../api/rclone";
import { driveStyle } from "../../components/driveStyle";
import { FolderIcon } from "../../components/FolderIcon";
import { Logo } from "../../components/Logo";
import { topLevel } from "../../drives";
import { useTheme } from "../../theme";
import { useDesktop } from "../../useDesktop";
import { useEngine } from "../../useEngine";
import { usePairs } from "../../usePairs";
import { usePreferences } from "../../usePreferences";
import { freeText, useStorage } from "../../useStorage";
import { pairState, shortPath, statusLine, whereText } from "./summary";

/** The popup that opens from the tray icon. */
export function TrayMenu() {
  useTheme(usePreferences().preferences?.theme);
  const engine = useEngine();
  const ready = engine.state === "ready";
  const desktop = useDesktop();
  const [accounts, setAccounts] = useState<Account[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const { storage, refresh } = useStorage(accounts ?? [], ready);
  const { pairs, error: pairsError, reload } = usePairs(refresh);
  const root = useRef<HTMLDivElement>(null);

  const loadAccounts = useCallback(
    () => listAccounts().then(setAccounts, (reason) => setError(String(reason))),
    [],
  );
  useEffect(() => {
    void loadAccounts();
  }, [loadAccounts]);

  // The window is kept while hidden, so look again each time it is opened.
  useEffect(() => {
    const opened = () => {
      setError(null);
      void loadAccounts();
      void reload();
      void desktop.reload();
      if (ready) accounts?.forEach((account) => refresh(account.id));
    };
    window.addEventListener("focus", opened);
    return () => window.removeEventListener("focus", opened);
  }, [accounts, ready, loadAccounts, reload, desktop.reload, refresh]);

  useEffect(() => {
    const dismiss = (event: KeyboardEvent) => event.key === "Escape" && void hideTray();
    window.addEventListener("keydown", dismiss);
    return () => window.removeEventListener("keydown", dismiss);
  }, []);

  const loaded = accounts !== null && pairs !== null;
  const height = useRef(0);
  useLayoutEffect(() => {
    if (!loaded || !root.current) return;
    const next = root.current.offsetHeight;
    if (next !== height.current) {
      height.current = next;
      void fitTray(next);
    }
  });

  const act = (action: Promise<unknown>) => {
    setError(null);
    action.catch((reason) => setError(String(reason)));
  };
  const accountOf = (pair: Pair) => accounts?.find((account) => account.id === pair.accountId);
  const syncing = pairs?.some((pair) => pair.progress) ?? false;

  return (
    <div ref={root} className={`tray${desktop.paused ? " paused" : syncing ? " syncing" : ""}`}>
      <header>
        <Logo size={36} />
        <div>
          <div className="tray-name">binbo</div>
          <div className="muted" role="status">
            {pairs && statusLine(pairs, desktop.paused, engine.state === "failed")}
          </div>
        </div>
      </header>

      {accounts && accounts.length > 0 && (
        <section aria-label="Drives">
          <div className="eyebrow">Drives</div>
          <ul className="tray-drives">
            {topLevel(accounts).map((account) => (
              <li key={account.id} style={driveStyle(account.colorSlot)}>
                <FolderIcon slot={account.colorSlot} size={22} />
                <span>
                  <span>{account.displayName}</span>
                  <span className="muted">{freeText(storage[account.id])}</span>
                </span>
              </li>
            ))}
          </ul>
        </section>
      )}

      <section aria-label="Folder pairs">
        <div className="eyebrow">Folder pairs</div>
        {pairs?.length === 0 && <p className="muted tray-empty">No folder pairs yet.</p>}
        <ul className="tray-pairs">
          {pairs?.map((pair) => {
            const state = pairState(pair, desktop.paused);
            const account = accountOf(pair);
            return (
              <li key={pair.id} style={account && driveStyle(account.colorSlot)}>
                <button onClick={() => act(showMain("sync"))} title={pair.localPath}>
                  <span className="tray-pair-line">
                    <span className="tray-pair-name">{shortPath(pair.localPath)}</span>
                    <span className={`tray-state tone-${state.tone}`}>{state.label}</span>
                  </span>
                  <span className="muted tray-where">
                    {account && <FolderIcon slot={account.colorSlot} size={13} />}
                    {whereText(pair, account)}
                  </span>
                  {state.percent !== null && (
                    <span className="meter">
                      <span style={{ width: `${state.percent}%` }} />
                    </span>
                  )}
                </button>
              </li>
            );
          })}
        </ul>
      </section>

      {(error ?? pairsError) && <p className="error" role="alert">{error ?? pairsError}</p>}

      <div className="tray-actions">
        <button className="primary" disabled={desktop.paused || !ready || !pairs?.length} onClick={() => act(syncAll())}>
          Sync all
        </button>
        <button aria-pressed={desktop.paused} onClick={() => act(setPaused(!desktop.paused))}>
          {desktop.paused ? "Resume" : "Pause all"}
        </button>
      </div>

      <div className="tray-menu">
        <button onClick={() => act(showMain())}>
          Open Binbo {desktop.shortcut && <span className="muted">Ctrl Alt B</span>}
        </button>
        <button onClick={() => act(showMain("settings"))}>Settings</button>
        <button onClick={() => act(quit())}>
          Quit Binbo <span className="muted">Stops all syncing</span>
        </button>
      </div>
    </div>
  );
}
