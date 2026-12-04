//! A plain-text summary to paste into a bug report. It holds no account names,
//! credentials or folder paths of its own; error messages may name files.

use std::fmt::Write;

use crate::{commands::App, error::Result, platform, preferences::Preferences};

pub fn report(app: &App, version: &str) -> Result<String> {
    let mut text = String::new();
    // Writing to a String cannot fail.
    let _ = writeln!(text, "Binbo {version} on {}", std::env::consts::OS);
    let _ = writeln!(text, "Sync engine: {:?}", app.engine.status());
    let _ = writeln!(text, "Drives: {}", app.db.accounts()?.len());
    let _ = writeln!(text, "{:?}", Preferences::load(&app.db)?);
    let _ = writeln!(text, "Paused: {}", app.sync.paused());
    let _ = writeln!(text, "Can mount: {}", platform::current().can_mount());
    for view in app.sync.pairs()? {
        let pair = view.pair;
        let _ = writeln!(
            text,
            "Pair {}: {:?}, {:?}, last run {:?} {:?}",
            pair.id, pair.settings.mode, pair.settings.schedule, pair.last_run_at, pair.last_status,
        );
        let latest = app.sync.history(pair.id)?.into_iter().next();
        if let Some(error) = latest.and_then(|job| job.report.error_summary) {
            let _ = writeln!(text, "  {error}");
        }
    }
    Ok(text)
}
