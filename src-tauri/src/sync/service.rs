//! Owns the pairs, the plan waiting for review, the runs in progress and the schedule.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex, MutexGuard, PoisonError,
    },
};

use serde::Serialize;
use tokio::{
    sync::{broadcast, watch},
    task::JoinHandle,
};

use super::{
    plan::{self, Action, Change, Confirm, Plan, Totals},
    rules,
    run::{Approval, Control, Progress, Report, Run},
    twoway, Job, Mode, Outcome, Pair, Settings,
};
use crate::{
    accounts,
    db::Db,
    drive::Root,
    error::{Error, Result},
    mounts,
    preferences::Preferences,
    rclone::engine::Engine,
};

/// The review lists this many changes of each kind. The totals cover all of them.
const SHOWN_PER_ACTION: usize = 300;
const HISTORY_LENGTH: u32 = 20;
const PAUSED_SETTING: &str = "paused";
/// Events nobody has read yet. A listener that falls behind only misses repeats.
const EVENT_BACKLOG: usize = 32;

#[derive(Debug, Clone)]
pub enum Event {
    /// A pair, a run or the pause switch changed.
    Changed,
    /// How far the check for a preview has got.
    Checking { looked: u64, expected: u64 },
    /// A run stopped because the user has to look first.
    NeedsReview(Pair),
}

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
    /// A two-way pair whose sides have to be compared from scratch.
    pub two_way_first: bool,
    pub add: Totals,
    pub update: Totals,
    pub trash: Totals,
    pub conflict: Totals,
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
    /// Unattended runs go one at a time, whether "Sync all" or the schedule asked.
    queue: tokio::sync::Mutex<()>,
    /// Held while a "Sync all" is waiting or working, so another does not pile up.
    syncing_all: Arc<tokio::sync::Mutex<()>>,
    paused: watch::Sender<bool>,
    events: broadcast::Sender<Event>,
}

#[derive(Clone)]
pub struct Service(Arc<Inner>);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Service {
    pub(crate) fn new(db: Arc<Db>, engine: Engine, private: PathBuf) -> Result<Self> {
        db.interrupt_running_jobs()?;
        let paused = db.setting(PAUSED_SETTING)?.as_deref() == Some("true");
        Ok(Self(Arc::new(Inner {
            db,
            engine,
            private,
            next_plan: AtomicU64::new(1),
            planning: Mutex::default(),
            pending: Mutex::default(),
            running: Mutex::default(),
            queue: tokio::sync::Mutex::default(),
            syncing_all: Arc::default(),
            paused: watch::Sender::new(paused),
            events: broadcast::Sender::new(EVENT_BACKLOG),
        })))
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.0.events.subscribe()
    }

    /// Tells listeners to look again.
    pub fn changed(&self) {
        self.emit(Event::Changed);
    }

    pub fn paused(&self) -> bool {
        *self.0.paused.borrow()
    }

    /// Runs in progress stop where they are and carry on when resumed.
    pub fn set_paused(&self, paused: bool) -> Result<()> {
        self.0.db.set_setting(PAUSED_SETTING, &paused.to_string())?;
        self.0.paused.send_replace(paused);
        self.changed();
        Ok(())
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
                if !unchanged {
                    twoway::forget(&self.state(id))?;
                }
                self.0.db.update_pair(id, &settings, !unchanged)?;
                id
            }
            None => {
                let id = self.0.db.insert_pair(&settings)?;
                // The database reuses numbers, so an earlier pair may have had this one.
                twoway::forget(&self.state(id))?;
                id
            }
        };
        self.changed();
        self.find(id)
    }

    /// Forgets the pair. No files on either side are touched.
    pub fn remove(&self, pair_id: i64) -> Result<()> {
        self.expect_idle(pair_id)?;
        self.0.db.delete_pair(pair_id)?;
        twoway::forget(&self.state(pair_id))?;
        self.changed();
        Ok(())
    }

    /// Holds back every pair on a drive until its changes have been reviewed again.
    pub fn require_review(&self, account_id: i64) -> Result<()> {
        for related in self.related(account_id)? {
            self.0.db.forget_reviews(related)?;
        }
        *lock(&self.0.pending) = None;
        self.changed();
        Ok(())
    }

    /// Does a dry run and keeps the result until it is started or replaced.
    pub async fn plan(&self, pair_id: Option<i64>, settings: &Settings) -> Result<PlanView> {
        if let Some(id) = pair_id {
            self.expect_idle(id)?;
        }
        let settings = self.checked(pair_id, settings)?;
        let drive = self.drive(&settings)?;
        // What a two-way pair remembers only holds for the folders it was saved with.
        let mut state = None;
        let mut first_review = true;
        if let Some(id) = pair_id {
            let pair = self.find(id)?;
            let unchanged = Settings {
                schedule: settings.schedule,
                ..pair.settings
            } == settings;
            if unchanged {
                state = Some(self.state(id));
                first_review = pair.reviewed_at.is_none();
            }
        }
        let limit = self.preferences()?.mass_delete_limit_pct;

        let (cancel, mut cancelled) = watch::channel(false);
        *lock(&self.0.planning) = Some(cancel);
        *lock(&self.0.pending) = None;
        // The last check of this pair knows best how much there is to look at.
        let count = pair_id.map(|id| format!("listed_{id}"));
        let last = match &count {
            Some(key) => self.0.db.setting(key)?.and_then(|text| text.parse().ok()),
            None => None,
        };
        let expected = match last {
            Some(listed) => listed,
            None => plan::estimate(&settings.local_path).await,
        };
        let looked = |looked| self.emit(Event::Checking { looked, expected });
        let plan = tokio::select! {
            biased;
            // Also ends when a newer plan takes this one's place.
            _ = cancelled.wait_for(|cancelled| *cancelled) => {
                return Err(Error::Invalid("The preview was cancelled.".into()));
            }
            plan = plan::build(&self.0.engine, &drive, &settings, limit, state.as_deref(), &looked) => plan?,
        };

        if let Some(key) = &count {
            self.0.db.set_setting(key, &plan.listed.to_string())?;
        }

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
        self.expect_resumed()?;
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
        let id = pair.id;
        if pair.settings.mode == Mode::OneWayDown {
            // Later runs take a missing folder to mean something went wrong.
            fs::create_dir_all(&pair.settings.local_path)?;
        }
        self.launch(pair, Approval::Reviewed(pending.plan))?;
        self.find(id)
    }

    /// "Sync all": every reviewed pair, one after another. Anything that would
    /// remove files waits for a review.
    pub async fn sync_all(&self) -> Result<()> {
        self.expect_resumed()?;
        let Ok(asked) = self.0.syncing_all.clone().try_lock_owned() else {
            return Ok(());
        };
        let ids = self.0.db.pairs()?.into_iter().map(|pair| pair.id).collect();
        let service = self.clone();
        tokio::spawn(async move {
            let _asked = asked;
            let _turn = service.0.queue.lock().await;
            service.run_each(ids, true).await;
        });
        Ok(())
    }

    /// Runs the scheduled checks that are due. A down-sync that would replace
    /// a file on this PC waits for a review.
    pub async fn run_due(&self) {
        // Nothing can run while the engine is starting; the next check will.
        if self.paused() || self.0.engine.client().is_err() {
            return;
        }
        let _turn = self.0.queue.lock().await;
        match self.0.db.due_pairs() {
            Ok(ids) => self.run_each(ids, false).await,
            Err(error) => log::error!("could not look for scheduled checks: {error}"),
        }
    }

    /// The run Binbo opens for each day: every reviewed pair, as a scheduled check
    /// would. False if one of them now needs the user.
    pub async fn run_daily(&self) -> Result<bool> {
        if self.paused() {
            return Ok(true);
        }
        let _turn = self.0.queue.lock().await;
        let ids = self.0.db.pairs()?.into_iter().map(|pair| pair.id).collect();
        self.run_each(ids, false).await;
        Ok(!self.0.db.pairs()?.iter().any(|pair| {
            pair.reviewed_at.is_some()
                && matches!(pair.last_status, Some(Outcome::Review | Outcome::Failed))
        }))
    }

    async fn run_each(&self, ids: Vec<i64>, replace_local: bool) {
        for id in ids {
            if self.paused() {
                break;
            }
            match self.launch_unreviewed(id, replace_local) {
                Ok(Some(run)) => {
                    if let Err(error) = run.await {
                        log::error!("the run of pair {id} stopped: {error}");
                    }
                }
                Ok(None) => {}
                Err(error) => log::warn!("pair {id} was not run: {error}"),
            }
        }
    }

    /// Starts a run nobody has just reviewed. Pairs that never were are left alone.
    fn launch_unreviewed(&self, id: i64, replace_local: bool) -> Result<Option<JoinHandle<()>>> {
        let pair = self.find(id)?;
        if pair.reviewed_at.is_none() || lock(&self.0.running).contains_key(&id) {
            return Ok(None);
        }
        // The folders may have changed since the pair was saved.
        let usable = self
            .checked(Some(id), &pair.settings)
            .and_then(|_| expect_folder(&pair.settings));
        if let Err(error) = usable {
            let job = self.0.db.start_job(id)?;
            let report = Report {
                status: Outcome::Failed,
                error_summary: Some(error.user_message()),
                ..Report::default()
            };
            self.0.db.finish_job(job, id, &report)?;
            self.changed();
            return Ok(None);
        }
        let approval = Approval::Unreviewed {
            limit_percent: self.preferences()?.mass_delete_limit_pct,
            replace_local,
        };
        self.launch(pair, approval).map(Some)
    }

    /// Runs a pair in the background.
    fn launch(&self, pair: Pair, approval: Approval) -> Result<JoinHandle<()>> {
        let drive = self.drive(&pair.settings)?;
        let preferences = self.preferences()?;
        let state = self.state(pair.id);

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

        self.changed();

        let service = self.clone();
        let control = Control {
            cancel: cancelled,
            paused: self.0.paused.subscribe(),
        };
        Ok(tokio::spawn(async move {
            let report = Run {
                engine: &service.0.engine,
                drive: &drive,
                settings: &pair.settings,
                approval: &approval,
                transfers: preferences.max_transfers,
                upload_limit_mb: preferences.upload_limit_mb,
                state: &state,
            }
            .execute(&progress, control)
            .await;
            let routine = matches!(approval, Approval::Unreviewed { .. });
            service.record(job, pair.id, routine, &report);
        }))
    }

    fn record(&self, job: i64, pair_id: i64, routine: bool, report: &Report) {
        log::info!("pair {pair_id} finished: {:?}", report.status);
        let nothing_done = report.status == Outcome::Ok
            && report.files_added + report.files_updated + report.files_trashed == 0;
        {
            let mut running = lock(&self.0.running);
            let saved = if routine && nothing_done {
                self.0.db.discard_job(job, pair_id)
            } else {
                self.0.db.finish_job(job, pair_id, report)
            };
            if let Err(error) = saved {
                log::error!("could not record the run of pair {pair_id}: {error}");
            }
            running.remove(&pair_id);
        }
        if report.status == Outcome::Review {
            if let Ok(pair) = self.find(pair_id) {
                self.emit(Event::NeedsReview(pair));
            }
        }
        self.changed();
    }

    /// Whether any pair is syncing right now.
    pub fn running(&self) -> bool {
        !lock(&self.0.running).is_empty()
    }

    pub fn cancel(&self, pair_id: i64) {
        if let Some(run) = lock(&self.0.running).get(&pair_id) {
            run.cancel.send_replace(true);
        }
    }

    /// The accounts that reach any of a drive's files, itself included.
    fn related(&self, account_id: i64) -> Result<Vec<i64>> {
        let account = accounts::find(&self.0.db, account_id)?;
        let mut accounts = self.0.db.accounts()?;
        accounts.retain(|other| accounts::share_files(&account, other));
        Ok(accounts.into_iter().map(|other| other.id).collect())
    }

    pub fn account_busy(&self, account_id: i64) -> Result<bool> {
        let related = self.related(account_id)?;
        let pairs = self.0.db.pairs()?;
        let running = lock(&self.0.running);
        Ok(pairs.iter().any(|pair| {
            related.contains(&pair.settings.account_id) && running.contains_key(&pair.id)
        }))
    }

    fn state(&self, pair_id: i64) -> PathBuf {
        self.0.private.join("twoway").join(pair_id.to_string())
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

    fn expect_resumed(&self) -> Result<()> {
        if self.paused() {
            return Err(Error::Invalid("Syncing is paused. Resume it first.".into()));
        }
        Ok(())
    }

    fn emit(&self, event: Event) {
        // Fails only when nobody is listening.
        let _ = self.0.events.send(event);
    }

    fn preferences(&self) -> Result<Preferences> {
        Preferences::load(&self.0.db)
    }

    fn checked(&self, pair_id: Option<i64>, settings: &Settings) -> Result<Settings> {
        let related = self.related(settings.account_id)?;
        if settings.mode == Mode::TwoWay && !self.drive(settings)?.supports_two_way() {
            return Err(Error::Invalid(
                "Two-way sync does not work with MEGA or a combined drive. Choose one \
                 direction."
                    .into(),
            ));
        }
        let settings = rules::check(
            settings,
            pair_id,
            &self.0.db.pairs()?,
            &self.0.private,
            |other| related.contains(&other),
        )?;
        if mounts::holds(&self.0.db, Path::new(&settings.local_path))? {
            return Err(Error::Invalid(
                "That folder is on a drive Binbo mounts. Choose a folder on this PC.".into(),
            ));
        }
        Ok(settings)
    }

    fn drive(&self, settings: &Settings) -> Result<Root> {
        accounts::root(&self.0.db, settings.account_id)
    }
}

/// A down-sync may create its folder when reviewed. If it has gone since, copying
/// everything into a new one would hide that it was moved or renamed.
fn expect_folder(settings: &Settings) -> Result<()> {
    if settings.mode == Mode::OneWayDown && !Path::new(&settings.local_path).is_dir() {
        return Err(Error::Invalid(format!(
            "Binbo cannot find {}. If it was moved or renamed, edit the pair. \
             Otherwise preview the changes to create it again.",
            settings.local_path
        )));
    }
    Ok(())
}

fn busy() -> Error {
    Error::Invalid("This pair is syncing. Wait for it to finish or cancel it.".into())
}

fn view(id: u64, first_review: bool, plan: &Plan) -> PlanView {
    let changes = [Action::Trash, Action::Conflict, Action::Update, Action::Add]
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
        two_way_first: plan.two_way.is_some_and(|two_way| two_way.first),
        add: plan.totals(Action::Add),
        update: plan.totals(Action::Update),
        trash: plan.totals(Action::Trash),
        conflict: plan.totals(Action::Conflict),
        destination_files: plan.destination_files,
        google_skipped: plan.google_skipped,
        shared_names: plan.shared_names,
        limit_percent: plan.limit_percent,
        confirm: plan.confirmation(),
        changes,
    }
}
