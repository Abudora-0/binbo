import { useEffect, useRef, useState } from "react";
import {
  cancelPlan,
  onCheckProgress,
  planSync,
  removePair,
  savePair,
  startSync,
  type Account,
  type CheckProgress,
  type Pair,
  type PairSettings,
  type Plan,
} from "../../api/rclone";
import { Dialog } from "../../components/Dialog";
import { Icon } from "../../components/Icon";
import { ProgressBar } from "../../components/ProgressBar";
import { topLevel } from "../../drives";
import type { StorageMap } from "../../useStorage";
import { useSubscription } from "../../useSubscription";
import { lookedText, percentChecked, remoteLabel } from "./labels";
import { PairCard } from "./PairCard";
import { PairForm } from "./PairForm";
import { Review } from "./Review";

interface Props {
  accounts: Account[];
  storage: StorageMap;
  pairs: Pair[] | null;
  loadError: string | null;
  ready: boolean;
  paused: boolean;
  syncWithoutAsking: boolean;
  onResume: () => void;
  onPairsChanged: () => Promise<unknown>;
}

interface Draft {
  pairId: number | null;
  settings: PairSettings;
}

type View =
  | { name: "list" }
  | { name: "form"; draft: Draft }
  | { name: "checking"; draft: Draft }
  | { name: "review"; draft: Draft; plan: Plan };

export function SyncScreen({ accounts, storage, pairs, loadError, ready, paused, syncWithoutAsking, onResume, onPairsChanged }: Props) {
  const [view, setView] = useState<View>({ name: "list" });
  const [check, setCheck] = useState<CheckProgress>({ looked: 0, expected: 0 });
  useSubscription(onCheckProgress, setCheck);
  const [error, setError] = useState<string | null>(null);
  const [starting, setStarting] = useState(false);
  const [saving, setSaving] = useState(false);
  const [removing, setRemoving] = useState<Pair | null>(null);
  /** Lets a dry run that finishes late be ignored. */
  const request = useRef(0);

  useEffect(
    () => () => {
      request.current++;
      void cancelPlan();
    },
    [],
  );

  const go = (next: View) => {
    setError(null);
    setView(next);
    if (next.name !== view.name) window.scrollTo(0, 0);
  };

  const draftOf = (pair: Pair): Draft => ({
    pairId: pair.id,
    settings: {
      accountId: pair.accountId,
      localPath: pair.localPath,
      remotePath: pair.remotePath,
      mode: pair.mode,
      skipGdocs: pair.skipGdocs,
      schedule: pair.schedule,
    },
  });

  const blank: Draft = {
    pairId: null,
    settings: {
      accountId: topLevel(accounts)[0]!.id,
      localPath: "",
      remotePath: "",
      mode: "one_way_up",
      skipGdocs: true,
      schedule: "manual",
    },
  };

  async function start(planId: number, acknowledged: boolean, phrase: string) {
    await startSync(planId, acknowledged, phrase);
    await onPairsChanged();
    go({ name: "list" });
  }

  /** `direct` skips the review when a reviewed pair has nothing to remove. */
  async function preview(draft: Draft, direct: boolean, fallback: View) {
    const mine = ++request.current;
    setCheck({ looked: 0, expected: 0 });
    go({ name: "checking", draft });
    try {
      const plan = await planSync(draft.pairId, draft.settings);
      if (mine !== request.current) return;
      if (direct && !plan.firstReview && !plan.twoWayFirst && plan.confirm === "nothing") {
        await start(plan.id, false, "");
      } else {
        go({ name: "review", draft, plan });
      }
    } catch (reason) {
      if (mine !== request.current) return;
      setView(fallback);
      setError(String(reason));
    }
  }

  function stopChecking() {
    request.current++;
    void cancelPlan();
    go({ name: "list" });
  }

  async function save(draft: Draft) {
    setSaving(true);
    try {
      await savePair(draft.pairId, draft.settings);
      await onPairsChanged();
      go({ name: "list" });
    } catch (reason) {
      setError(String(reason));
    }
    setSaving(false);
  }

  const accountOf = (id: number) => accounts.find((account) => account.id === id);

  if (view.name === "form") {
    const { draft } = view;
    const withSettings = (settings: PairSettings): Draft => ({ ...draft, settings });
    return (
      <PairForm
        title={draft.pairId === null ? "New folder pair" : "Edit folder pair"}
        accounts={accounts}
        storage={storage}
        initial={draft.settings}
        ready={ready}
        saving={saving}
        error={error}
        onPreview={(settings) => void preview(withSettings(settings), false, { name: "form", draft: withSettings(settings) })}
        onSave={(settings) => void save(withSettings(settings))}
        onBack={() => go({ name: "list" })}
      />
    );
  }

  if (view.name === "checking") {
    return (
      <section className="panel checking">
        <h1>Checking both folders</h1>
        <div className="accent-bar" />
        <p className="muted" role="status">
          Dry run of {view.draft.settings.localPath}
        </p>
        <ProgressBar percent={percentChecked(check)} label="Check progress" />
        {check.looked > 0 && <p className="muted">{lookedText(check.looked)}</p>}
        <p className="helper-line">
          <Icon name="check" />
          Nothing is being changed
        </p>
        <div className="toolbar">
          <button onClick={stopChecking}>Cancel</button>
        </div>
      </section>
    );
  }

  if (view.name === "review") {
    const { draft, plan } = view;
    const account = accountOf(draft.settings.accountId);
    if (!account) return <p className="error" role="alert">That drive is no longer in Binbo.</p>;
    return (
      <Review
        key={plan.id}
        account={account}
        settings={draft.settings}
        plan={plan}
        error={error}
        starting={starting}
        onStart={async (acknowledged, phrase) => {
          setStarting(true);
          try {
            await start(plan.id, acknowledged, phrase);
          } catch (reason) {
            setError(String(reason));
          }
          setStarting(false);
        }}
        onEdit={() => go({ name: "form", draft })}
        onCancel={() => go({ name: "list" })}
      />
    );
  }

  return (
    <section className="panel">
      <div className="split">
        <h1>Sync pairs</h1>
        <button className="primary" onClick={() => go({ name: "form", draft: blank })}>
          <Icon name="plus" />
          New pair
        </button>
      </div>
      <div className="accent-bar" />
      {(error ?? loadError) && <p className="error" role="alert">{error ?? loadError}</p>}
      {paused && (
        <div className="notice" role="status">
          <span>Syncing is paused</span>
          <button onClick={onResume}>Resume</button>
        </div>
      )}
      {pairs === null && !loadError && <p className="muted" role="status">Loading…</p>}
      {pairs?.length === 0 && (
        <div className="empty">
          <Icon name="sync" size={40} />
          <strong>No folder pairs yet</strong>
          <span className="muted">Keep a folder on this PC synced with a drive</span>
        </div>
      )}
      <ul className="pairs">
        {pairs?.map((pair) => {
          // The pairs of a drive that was just removed can be listed for a moment longer.
          const account = accountOf(pair.accountId);
          return (
            account && (
              <PairCard
                key={pair.id}
                pair={pair}
                account={account}
                ready={ready}
                paused={paused}
                onSync={() => void preview(draftOf(pair), syncWithoutAsking, { name: "list" })}
                // Sync now already shows the changes unless it was told not to ask.
                onPreview={syncWithoutAsking ? () => void preview(draftOf(pair), false, { name: "list" }) : undefined}
                onEdit={() => go({ name: "form", draft: draftOf(pair) })}
                onRemove={() => setRemoving(pair)}
              />
            )
          );
        })}
      </ul>
      {removing && (
        <Dialog
          title="Remove this pair?"
          submitLabel="Remove pair"
          tone="trash"
          onSubmit={async () => {
            await removePair(removing.id);
            await onPairsChanged();
          }}
          onClose={() => setRemoving(null)}
        >
          <p>
            Binbo stops syncing <strong>{removing.localPath}</strong> with{" "}
            <strong>{remoteLabel(removing.remotePath)}</strong>.
          </p>
          <p className="helper-line">
            <Icon name="check" />
            No files are changed on either side
          </p>
        </Dialog>
      )}
    </section>
  );
}
