//! Folder pairs and their run history in the database.

use rusqlite::{params, types::Type, OptionalExtension, Row};
use serde::{de::DeserializeOwned, Serialize};
use serde_json::Value;

use super::{run::Report, Job, Outcome, Pair, Schedule, Settings};
use crate::{db::Db, error::Result};

const PAIR_COLUMNS: &str = "id, account_id, local_path, remote_path, mode, skip_gdocs, schedule, \
                            enabled, reviewed_at, last_run_at, last_status";
const NOW: &str = "strftime('%Y-%m-%dT%H:%M:%SZ', 'now')";

/// Enums are stored as the same words the frontend sees.
fn to_text(value: impl Serialize) -> String {
    match serde_json::to_value(value) {
        Ok(Value::String(text)) => text,
        other => unreachable!("not a plain enum: {other:?}"),
    }
}

fn from_text<T: DeserializeOwned>(row: &Row, column: usize) -> rusqlite::Result<T> {
    let text: String = row.get(column)?;
    serde_json::from_value(Value::String(text)).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(column, Type::Text, Box::new(error))
    })
}

fn pair_from_row(row: &Row) -> rusqlite::Result<Pair> {
    let finished: Option<String> = row.get(10)?;
    Ok(Pair {
        id: row.get(0)?,
        settings: Settings {
            account_id: row.get(1)?,
            local_path: row.get(2)?,
            remote_path: row.get(3)?,
            mode: from_text(row, 4)?,
            skip_gdocs: row.get(5)?,
            schedule: from_text(row, 6)?,
        },
        enabled: row.get(7)?,
        reviewed_at: row.get(8)?,
        last_run_at: row.get(9)?,
        last_status: finished.map(|_| from_text(row, 10)).transpose()?,
    })
}

fn job_from_row(row: &Row) -> rusqlite::Result<Job> {
    let count = |column| row.get::<_, i64>(column).map(|n| n as u64);
    Ok(Job {
        id: row.get(0)?,
        started_at: row.get(1)?,
        finished_at: row.get(2)?,
        report: Report {
            status: from_text(row, 3)?,
            files_added: count(4)?,
            files_updated: count(5)?,
            files_trashed: count(6)?,
            bytes: count(7)?,
            error_summary: row.get(8)?,
        },
    })
}

impl Db {
    pub(super) fn pairs(&self) -> Result<Vec<Pair>> {
        let connection = self.lock();
        let mut statement = connection.prepare(&format!(
            "SELECT {PAIR_COLUMNS} FROM folder_pairs ORDER BY id"
        ))?;
        let pairs = statement
            .query_map([], pair_from_row)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(pairs)
    }

    pub(super) fn pair(&self, id: i64) -> Result<Option<Pair>> {
        Ok(self
            .lock()
            .query_row(
                &format!("SELECT {PAIR_COLUMNS} FROM folder_pairs WHERE id = ?1"),
                [id],
                pair_from_row,
            )
            .optional()?)
    }

    pub(super) fn insert_pair(&self, settings: &Settings) -> Result<i64> {
        Ok(self.lock().query_row(
            "INSERT INTO folder_pairs
                 (account_id, local_path, remote_path, mode, skip_gdocs, schedule)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             RETURNING id",
            params![
                settings.account_id,
                settings.local_path,
                settings.remote_path,
                to_text(settings.mode),
                settings.skip_gdocs,
                to_text(settings.schedule),
            ],
            |row| row.get(0),
        )?)
    }

    /// `forget_review` is set when the change affects what a run would do.
    pub(super) fn update_pair(
        &self,
        id: i64,
        settings: &Settings,
        forget_review: bool,
    ) -> Result<()> {
        self.lock().execute(
            "UPDATE folder_pairs SET
                 account_id = ?2, local_path = ?3, remote_path = ?4, mode = ?5,
                 skip_gdocs = ?6, schedule = ?7,
                 reviewed_at = CASE WHEN ?8 THEN NULL ELSE reviewed_at END,
                 last_status = CASE WHEN ?8 THEN NULL ELSE last_status END
             WHERE id = ?1",
            params![
                id,
                settings.account_id,
                settings.local_path,
                settings.remote_path,
                to_text(settings.mode),
                settings.skip_gdocs,
                to_text(settings.schedule),
                forget_review,
            ],
        )?;
        Ok(())
    }

    pub(super) fn forget_reviews(&self, account_id: i64) -> Result<()> {
        self.lock().execute(
            "UPDATE folder_pairs SET reviewed_at = NULL, last_status = NULL
             WHERE account_id = ?1",
            [account_id],
        )?;
        Ok(())
    }

    pub(super) fn delete_pair(&self, id: i64) -> Result<()> {
        self.lock()
            .execute("DELETE FROM folder_pairs WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Records the start of a reviewed run.
    pub(super) fn start_job(&self, pair_id: i64) -> Result<i64> {
        let mut connection = self.lock();
        let transaction = connection.transaction()?;
        let running = to_text(Outcome::Running);
        let job = transaction.query_row(
            &format!(
                "INSERT INTO sync_jobs (pair_id, started_at, status) VALUES (?1, {NOW}, ?2)
                 RETURNING id"
            ),
            params![pair_id, running],
            |row| row.get(0),
        )?;
        transaction.execute(
            &format!(
                "UPDATE folder_pairs SET reviewed_at = {NOW}, last_run_at = {NOW},
                     last_status = ?2 WHERE id = ?1"
            ),
            params![pair_id, running],
        )?;
        transaction.commit()?;
        Ok(job)
    }

    pub(super) fn finish_job(&self, job: i64, pair_id: i64, report: &Report) -> Result<()> {
        let mut connection = self.lock();
        let transaction = connection.transaction()?;
        let status = to_text(report.status);
        transaction.execute(
            &format!(
                "UPDATE sync_jobs SET finished_at = {NOW}, status = ?2, files_added = ?3,
                     files_updated = ?4, files_trashed = ?5, bytes = ?6, error_summary = ?7
                 WHERE id = ?1"
            ),
            params![
                job,
                status,
                report.files_added as i64,
                report.files_updated as i64,
                report.files_trashed as i64,
                report.bytes as i64,
                report.error_summary,
            ],
        )?;
        transaction.execute(
            "UPDATE folder_pairs SET last_status = ?2,
                 reviewed_at = CASE WHEN ?3 THEN NULL ELSE reviewed_at END
             WHERE id = ?1",
            params![pair_id, status, report.status == Outcome::Review],
        )?;
        if report.status == Outcome::Failed {
            // Retries that keep failing the same way are one entry, not a full history.
            transaction.execute(
                "DELETE FROM sync_jobs
                 WHERE id = (SELECT max(id) FROM sync_jobs WHERE pair_id = ?1 AND id < ?2)
                   AND status = ?3 AND error_summary IS ?4
                   AND files_added + files_updated + files_trashed = 0",
                params![pair_id, job, status, report.error_summary],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }

    /// Forgets a run that found nothing to do, so routine checks do not fill the history.
    pub(super) fn discard_job(&self, job: i64, pair_id: i64) -> Result<()> {
        let mut connection = self.lock();
        let transaction = connection.transaction()?;
        transaction.execute("DELETE FROM sync_jobs WHERE id = ?1", [job])?;
        transaction.execute(
            "UPDATE folder_pairs SET last_status = ?2 WHERE id = ?1",
            params![pair_id, to_text(Outcome::Ok)],
        )?;
        transaction.commit()?;
        Ok(())
    }

    /// Reviewed pairs whose scheduled check is due. One that failed or was cut off
    /// is tried again soon, since the cause is often a network that was not up yet.
    pub(super) fn due_pairs(&self) -> Result<Vec<i64>> {
        let connection = self.lock();
        let mut statement = connection.prepare(
            "SELECT id FROM folder_pairs
             WHERE enabled AND reviewed_at IS NOT NULL AND schedule != ?1
               AND (last_run_at IS NULL OR last_run_at <= strftime(
                       '%Y-%m-%dT%H:%M:%SZ', 'now',
                       CASE WHEN last_status IN (?3, ?4) THEN '-15 minutes'
                            WHEN schedule = ?2 THEN '-1 hour'
                            ELSE '-1 day' END))
             ORDER BY id",
        )?;
        let ids = statement
            .query_map(
                params![
                    to_text(Schedule::Manual),
                    to_text(Schedule::Hourly),
                    to_text(Outcome::Failed),
                    to_text(Outcome::Interrupted),
                ],
                |row| row.get(0),
            )?
            .collect::<rusqlite::Result<_>>()?;
        Ok(ids)
    }

    /// Anything still marked as running was cut off when Binbo last closed.
    pub(super) fn interrupt_running_jobs(&self) -> Result<()> {
        let running = to_text(Outcome::Running);
        let interrupted = to_text(Outcome::Interrupted);
        let mut connection = self.lock();
        let transaction = connection.transaction()?;
        transaction.execute(
            &format!("UPDATE sync_jobs SET status = ?2, finished_at = {NOW} WHERE status = ?1"),
            params![running, interrupted],
        )?;
        transaction.execute(
            "UPDATE folder_pairs SET last_status = ?2 WHERE last_status = ?1",
            params![running, interrupted],
        )?;
        transaction.commit()?;
        Ok(())
    }

    pub(super) fn jobs(&self, pair_id: i64, limit: u32) -> Result<Vec<Job>> {
        let connection = self.lock();
        let mut statement = connection.prepare(
            "SELECT id, started_at, finished_at, status, files_added, files_updated,
                    files_trashed, bytes, error_summary
             FROM sync_jobs WHERE pair_id = ?1 ORDER BY id DESC LIMIT ?2",
        )?;
        let jobs = statement
            .query_map(params![pair_id, limit], job_from_row)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(jobs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::Mode;

    fn db_with_pair() -> (tempfile::TempDir, Db, i64) {
        let folder = tempfile::tempdir().unwrap();
        let db = Db::open(&folder.path().join("binbo.db")).unwrap();
        let account = db
            .insert_account("Personal", "gd_a", crate::provider::Provider::Google)
            .unwrap();
        let pair = db
            .insert_pair(&Settings {
                account_id: account.id,
                local_path: r"D:\Thesis".into(),
                remote_path: "Thesis".into(),
                mode: Mode::OneWayUp,
                skip_gdocs: true,
                schedule: Schedule::Manual,
            })
            .unwrap();
        (folder, db, pair)
    }

    #[test]
    fn records_runs() {
        let (_folder, db, id) = db_with_pair();
        assert_eq!(db.pair(id).unwrap().unwrap().last_status, None);

        let job = db.start_job(id).unwrap();
        let report = Report {
            status: Outcome::Ok,
            files_added: 3,
            ..Report::default()
        };
        db.finish_job(job, id, &report).unwrap();

        let pair = db.pair(id).unwrap().unwrap();
        assert_eq!(pair.last_status, Some(Outcome::Ok));
        assert!(pair.reviewed_at.is_some());
        assert_eq!(db.jobs(id, 10).unwrap()[0].report.files_added, 3);
    }

    #[test]
    fn marks_cut_off_runs() {
        let (_folder, db, id) = db_with_pair();
        db.start_job(id).unwrap();
        db.interrupt_running_jobs().unwrap();
        assert_eq!(
            db.pair(id).unwrap().unwrap().last_status,
            Some(Outcome::Interrupted)
        );
        assert!(db.jobs(id, 10).unwrap()[0].finished_at.is_some());
    }

    #[test]
    fn changing_a_pair_asks_for_a_new_review() {
        let (_folder, db, id) = db_with_pair();
        db.start_job(id).unwrap();
        let mut settings = db.pair(id).unwrap().unwrap().settings;
        db.update_pair(id, &settings, false).unwrap();
        assert!(db.pair(id).unwrap().unwrap().reviewed_at.is_some());
        settings.remote_path = "Other".into();
        db.update_pair(id, &settings, true).unwrap();
        assert!(db.pair(id).unwrap().unwrap().reviewed_at.is_none());
    }

    #[test]
    fn schedules_only_reviewed_pairs_that_are_due() {
        let (_folder, db, id) = db_with_pair();
        let mut settings = db.pair(id).unwrap().unwrap().settings;
        settings.schedule = Schedule::Hourly;
        db.update_pair(id, &settings, false).unwrap();
        assert!(db.due_pairs().unwrap().is_empty(), "never reviewed");

        let job = db.start_job(id).unwrap();
        assert!(db.due_pairs().unwrap().is_empty(), "just ran");
        let ok = Report {
            status: Outcome::Ok,
            ..Report::default()
        };
        db.finish_job(job, id, &ok).unwrap();

        let ran = |ago: &str| {
            db.lock()
                .execute(
                    "UPDATE folder_pairs SET last_run_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now', ?1)",
                    [ago],
                )
                .unwrap();
        };
        ran("-2 hours");
        assert_eq!(db.due_pairs().unwrap(), [id]);

        settings.schedule = Schedule::Daily;
        db.update_pair(id, &settings, false).unwrap();
        assert!(db.due_pairs().unwrap().is_empty(), "not a day yet");
        ran("-25 hours");
        assert_eq!(db.due_pairs().unwrap(), [id]);

        settings.schedule = Schedule::Manual;
        db.update_pair(id, &settings, false).unwrap();
        assert!(db.due_pairs().unwrap().is_empty());
    }

    #[test]
    fn retries_failed_checks_soon_and_lists_them_once() {
        let (_folder, db, id) = db_with_pair();
        let mut settings = db.pair(id).unwrap().unwrap().settings;
        settings.schedule = Schedule::Daily;
        db.update_pair(id, &settings, false).unwrap();
        let offline = Report {
            status: Outcome::Failed,
            error_summary: Some("offline".into()),
            ..Report::default()
        };
        for _ in 0..3 {
            let job = db.start_job(id).unwrap();
            db.finish_job(job, id, &offline).unwrap();
        }
        assert_eq!(db.jobs(id, 10).unwrap().len(), 1);
        assert!(db.due_pairs().unwrap().is_empty(), "just failed");
        db.lock()
            .execute(
                "UPDATE folder_pairs SET last_run_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-20 minutes')",
                [],
            )
            .unwrap();
        assert_eq!(db.due_pairs().unwrap(), [id]);
    }

    #[test]
    fn pairs_go_with_their_account() {
        let (_folder, db, id) = db_with_pair();
        db.start_job(id).unwrap();
        let account = db.pair(id).unwrap().unwrap().settings.account_id;
        db.delete_account(account).unwrap();
        assert!(db.pairs().unwrap().is_empty());
        assert!(db.jobs(id, 10).unwrap().is_empty());
    }
}
