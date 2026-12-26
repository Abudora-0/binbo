import { useCallback, useEffect, useState } from "react";
import { keepWorking, listAccounts, type Account, type Entry } from "../api/rclone";
import { EngineNotice } from "../components/EngineNotice";
import { Logo } from "../components/Logo";
import { TransferList } from "../components/TransferList";
import { useTheme } from "../theme";
import { useEngine } from "../useEngine";
import { useStorage } from "../useStorage";
import { AddFromPc } from "./AddFromPc";
import { DriveList } from "./DriveList";
import type { FileActions } from "./FileList";
import { Folder } from "./Folder";
import { PreviewScreen } from "./PreviewScreen";
import { Search } from "./Search";
import { useCopies } from "./useCopies";
import { allowZoom } from "./zoom";
import "@fontsource/poppins/latin-400.css";
import "@fontsource/poppins/latin-500.css";
import "@fontsource/poppins/latin-600.css";
import "@fontsource/poppins/latin-ext-400.css";
import "@fontsource/poppins/latin-ext-500.css";
import "@fontsource/poppins/latin-ext-600.css";
import "./phone.css";

export interface Preview {
  entry: Entry;
  /** The folder it is in. */
  parent: string;
  /** Its id, when another file there has the same name. */
  file: string | null;
}

interface Place {
  accountId: number;
  path: string;
  /** What is being searched for, on the search screen. */
  search?: string;
  preview?: Preview;
}

type Screen = Place | "import" | null;

export function PhoneApp() {
  useTheme(undefined);
  useEffect(() => allowZoom(false), []);
  const engine = useEngine();
  const ready = engine.state === "ready";
  const [accounts, setAccounts] = useState<Account[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const { storage, problems, refresh } = useStorage(accounts ?? [], ready);
  /** Goes up when a drive's files change, so lists are read again. */
  const [revision, setRevision] = useState(0);
  const changed = useCallback(() => setRevision((current) => current + 1), []);
  const copies = useCopies(changed);
  useEffect(() => {
    keepWorking(copies.running).catch((reason) => console.warn(reason));
  }, [copies.running]);

  // Kept in the history, so the phone's back button walks back through the screens.
  const [screen, setScreen] = useState<Screen>(history.state);
  useEffect(() => {
    const back = (event: PopStateEvent) => setScreen(event.state);
    window.addEventListener("popstate", back);
    return () => window.removeEventListener("popstate", back);
  }, []);
  const open = (next: Screen) => {
    history.pushState(next, "");
    setScreen(next);
    window.scrollTo(0, 0);
  };
  const back = () => history.back();

  const load = useCallback(() => {
    setError(null);
    listAccounts().then(setAccounts, (reason) => setError(String(reason)));
  }, []);
  useEffect(load, [load]);

  const reload = async () => {
    const next = await listAccounts();
    setAccounts(next);
    // A drive added again keeps its number, so its space and files are read anew.
    next.forEach((each) => refresh(each.id));
    changed();
  };
  const added = async () => {
    await reload();
    // The user may have gone elsewhere while the drives were being added.
    if (history.state === "import") back();
  };

  const place = screen !== "import" ? screen : null;
  const account = accounts?.find((each) => each.id === place?.accountId);

  function page() {
    if (screen === "import") return ready && <AddFromPc onDone={added} onBack={back} />;
    if (!account || !place) {
      return (
        accounts && (
          <DriveList
            accounts={accounts}
            storage={storage}
            problems={problems}
            onOpen={(accountId) => open({ accountId, path: "" })}
            onImport={() => open("import")}
            onRemoved={reload}
          />
        )
      );
    }
    if (!ready) return null;
    if (place.preview) {
      return <PreviewScreen account={account} preview={place.preview} copies={copies} onBack={back} />;
    }

    const actions: FileActions = {
      account,
      accounts: accounts!,
      copies,
      onFolder: (path) => open({ accountId: account.id, path }),
      onPreview: (preview) => open({ ...place, preview }),
      onChanged: changed,
    };
    if (place.search !== undefined) {
      return (
        <Search
          {...actions}
          wanted={place.search}
          revision={revision}
          // Kept with the screen, so coming back from a result finds it again.
          onWanted={(search) => {
            const next = { ...place, search };
            history.replaceState(next, "");
            setScreen(next);
          }}
          onBack={back}
        />
      );
    }
    return (
      <Folder
        {...actions}
        key={`${account.id}/${place.path}`}
        path={place.path}
        revision={revision}
        onSearch={() => open({ ...place, search: "" })}
        onBack={back}
      />
    );
  }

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
        {page()}
      </main>
      <div className="phone-dock">
        {copies.notice && (
          <div className="notice" role="status">
            <span>{copies.notice}</span>
            <button onClick={copies.dismissNotice}>OK</button>
          </div>
        )}
        <TransferList transfers={copies.transfers} accounts={accounts ?? []} />
      </div>
    </div>
  );
}
