//! Owns the pairs, the plan waiting for review and the runs in progress.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex, MutexGuard, PoisonError,
    },
};

use serde::Serialize;
use tokio::sync::watch;

use super::{
    plan::{self, Action, Change, Confirm, Plan, Totals},
    rules,
    run::{Progress, Run},
    Job, Pair, Schedule, Settings,
};
use crate::{
    accounts,
    db::Db,
    drive::Root,
    error::{Error, Result},
    rclone::engine::Engine,
};

/// The review lists this many changes of each kind. The totals cover all of them.
const SHOWN_PER_ACTION: usize = 300;
const HISTORY_LENGTH: u32 = 20;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairView {
    #[serde(flatten)]
    pub pair: Pair,
    /// Present while the pair is syncing.
    pub progress: Option<Progress>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanView {
    pub id: u64,
    /// The pair has never run with these settings.
    pub first_review: bool,
    pub add: Totals,
    pub update: Totals,
    pub trash: Totals,
    pub destination_files: u64,
    pub google_skipped: u64,
    pub shared_names: u64,
    pub limit_percent: u64,
    pub confirm: Confirm,
    pub changes: Vec<Change>,
}

struct Pending {
    id: u64,
    pair_id: Option<i64>,
    settings: Settings,
    plan: Plan,
}

struct Running {
    progress: watch::Receiver<Progress>,
    cancel: watch::Sender<bool>,
}

struct Inner {
    db: Arc<Db>,
    engine: Engine,
    /// Binbo's own data folder, which no pair may touch.
    private: PathBuf,
    next_plan: AtomicU64,
    /// Dropping or signalling this stops the dry run in progress.
    planning: Mutex<Option<watch::Sender<bool>>>,
    pending: Mutex<Option<Pending>>,
    running: Mutex<HashMap<i64, Running>>,
}

#[derive(Clone)]
pub struct Service(Arc<Inner>);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Service {
    pub(crate) fn new(db: Arc<Db>, engine: Engine, private: PathBuf) -> Result<Self> {
        db.interrupt_running_jobs()?;
        Ok(Self(Arc::new(Inner {
            db,
            engine,
            private,
            next_plan: AtomicU64::new(1),
            planning: Mutex::default(),
            pending: Mutex::default(),
            running: Mutex::default(),
        })))
    }

    pub fn pairs(&self) -> Result<Vec<PairView>> {
        let pairs = self.0.db.pairs()?;
        let running = lock(&self.0.running);
        Ok(pairs
            .into_iter()
            .map(|pair| PairView {
                progress: running
                    .get(&pair.id)
                    .map(|run| run.progress.borrow().clone()),
                pair,
            })
            .collect())
    }

    pub fn history(&self, pair_id: i64) -> Result<Vec<Job>> {
        self.0.db.jobs(pair_id, HISTORY_LENGTH)
    }

    pub fn save(&self, pair_id: Option<i64>, settings: &Settings) -> Result<Pair> {
        if let Some(id) = pair_id {
            self.expect_idle(id)?;
        }
        let settings = self.checked(pair_id, settings)?;
        let id = match pair_id {
            Some(id) => {
                let old = self.find(id)?.settings;
                let unchanged = Settings {
                    schedule: settings.schedule,
                    ..old
                } == settings;
                self.0.db.update_pair(id, &settings, !unchanged)?;
                id
            }
            None => self.0.db.insert_pair(&settings)?,
        };
        self.find(id)
    }

    /// Forgets the pair. No files on either side are touched.
    pub fn remove(&self, pair_id: i64) -> Result<()> {
        self.expect_idle(pair_id)?;
        self.0.db.delete_pair(pair_id)
    }

    /// Does a dry run and keeps the result until it is started or replaced.
    pub async fn plan(&self, pair_id: Option<i64>, settings: &Settings) -> Result<PlanView> {
        if let Some(id) = pair_id {
            self.expect_idle(id)?;
        }
        let settings = self.checked(pair_id, settings)?;
        let drive = self.drive(&settings)?;
        let first_review = match pair_id {
            Some(id) => {
                let pair = self.find(id)?;
                pair.reviewed_at.is_none()
                    || Settings {
                        schedule: Schedule::Manual,
                        ..pair.settings
                    } != Settings {
                        schedule: Schedule::Manual,
                        ..settings.clone()
                    }
            }
            None => true,
        };

        let (cancel, mut cancelled) = watch::channel(false);
        *lock(&self.0.planning) = Some(cancel);
        *lock(&self.0.pending) = None;
        let plan = tokio::select! {
            biased;
            // Also ends when a newer plan takes this one's place.
            _ = cancelled.wait_for(|cancelled| *cancelled) => {
                return Err(Error::Invalid("The preview was cancelled.".into()));
            }
            plan = plan::build(&self.0.engine, &drive, &settings, self.limit_percent()?) => plan?,
        };

        let id = self.0.next_plan.fetch_add(1, Ordering::Relaxed);
        let view = view(id, first_review, &plan);
        *lock(&self.0.pending) = Some(Pending {
            id,
            pair_id,
            settings,
            plan,
        });
        Ok(view)
    }

    pub fn cancel_plan(&self) {
        if let Some(cancel) = lock(&self.0.planning).as_ref() {
            cancel.send_replace(true);
        }
    }

    /// Saves the reviewed pair if needed and runs it in the background.
    pub async fn start(&self, plan_id: u64, acknowledged: bool, phrase: &str) -> Result<Pair> {
        let pending = {
            let mut slot = lock(&self.0.pending);
            match slot.take() {
                Some(pending) if pending.id == plan_id => {
                    if let Err(error) = pending.plan.confirm(acknowledged, phrase) {
                        *slot = Some(pending);
                        return Err(error);
                    }
                    pending
                }
                other => {
                    *slot = other;
                    return Err(Error::Invalid(
                        "That preview is out of date. Preview the changes again.".into(),
                    ));
                }
            }
        };
        let pair = self.save(pending.pair_id, &pending.settings)?;
        let drive = self.drive(&pair.settings)?;
        let transfers = self.transfers()?;

        let (progress, progress_seen) = watch::channel(Progress::default());
        let (cancel, cancelled) = watch::channel(false);
        let job = {
            let mut running = lock(&self.0.running);
            if running.contains_key(&pair.id) {
                return Err(busy());
            }
            let job = self.0.db.start_job(pair.id)?;
            running.insert(
                pair.id,
                Running {
                    progress: progress_seen,
                    cancel,
                },
            );
            job
        };

        let service = self.clone();
        let (pair_id, settings) = (pair.id, pair.settings.clone());
        tokio::spawn(async move {
            let report = Run {
                engine: &service.0.engine,
                drive: &drive,
                settings: &settings,
                reviewed: &pending.plan,
                transfers,
            }
            .execute(&progress, cancelled)
            .await;
            log::info!("pair {pair_id} finished: {:?}", report.status);
            let mut running = lock(&service.0.running);
            if let Err(error) = service.0.db.finish_job(job, pair_id, &report) {
                log::error!("could not record the run of pair {pair_id}: {error}");
            }
            running.remove(&pair_id);
        });
        self.find(pair.id)
    }

    pub fn cancel(&self, pair_id: i64) {
        if let Some(run) = lock(&self.0.running).get(&pair_id) {
            run.cancel.send_replace(true);
        }
    }

    pub fn account_busy(&self, account_id: i64) -> Result<bool> {
        let pairs = self.0.db.pairs()?;
        let running = lock(&self.0.running);
        Ok(pairs
            .iter()
            .any(|pair| pair.settings.account_id == account_id && running.contains_key(&pair.id)))
    }

    fn find(&self, id: i64) -> Result<Pair> {
        self.0
            .db
            .pair(id)?
            .ok_or_else(|| Error::Invalid("That pair no longer exists.".into()))
    }

    fn expect_idle(&self, pair_id: i64) -> Result<()> {
        if lock(&self.0.running).contains_key(&pair_id) {
            return Err(busy());
        }
        Ok(())
    }

    fn checked(&self, pair_id: Option<i64>, settings: &Settings) -> Result<Settings> {
        accounts::find(&self.0.db, settings.account_id)?;
        rules::check(settings, pair_id, &self.0.db.pairs()?, &self.0.private)
    }

    fn drive(&self, settings: &Settings) -> Result<Root> {
        let account = accounts::find(&self.0.db, settings.account_id)?;
        Ok(Root::google(&account.rclone_remote_name))
    }

    /// The share of a pair's files that may be removed before typing is required.
    fn limit_percent(&self) -> Result<u64> {
        self.number("mass_delete_limit_pct", 20, 10, 30)
    }

    fn transfers(&self) -> Result<u64> {
        self.number("max_transfers", 4, 1, 8)
    }

    fn number(&self, key: &str, default: u64, min: u64, max: u64) -> Result<u64> {
        let stored = self.0.db.setting(key)?;
        Ok(stored
            .and_then(|value| value.parse().ok())
            .map_or(default, |value: u64| value.clamp(min, max)))
    }
}

fn busy() -> Error {
    Error::Invalid("This pair is syncing. Wait for it to finish or cancel it.".into())
}

fn view(id: u64, first_review: bool, plan: &Plan) -> PlanView {
    let changes = [Action::Trash, Action::Update, Action::Add]
        .into_iter()
        .flat_map(|action| {
            plan.changes
                .iter()
                .filter(move |change| change.action == action)
                .take(SHOWN_PER_ACTION)
                .cloned()
        })
        .collect();
    PlanView {
        id,
        first_review,
        add: plan.totals(Action::Add),
        update: plan.totals(Action::Update),
        trash: plan.totals(Action::Trash),
        destination_files: plan.destination_files,
        google_skipped: plan.google_skipped,
        shared_names: plan.shared_names,
        limit_percent: plan.limit_percent,
        confirm: plan.confirmation(),
        changes,
    }
}
