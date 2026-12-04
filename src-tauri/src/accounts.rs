use std::time::Duration;

use serde_json::{json, Value};
use tokio::{
    sync::Notify,
    time::{sleep, Instant},
};

use crate::{
    db::{Account, Db},
    error::{Error, Result},
    google::Credentials,
    random,
    rclone::client::Client,
};

const PROVIDER: &str = "gdrive";
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(5 * 60);
const POLL_INTERVAL: Duration = Duration::from_millis(500);
const MAX_NAME_LENGTH: usize = 40;

/// Runs rclone's browser sign-in and records the account once Drive answers.
/// Nothing is left in the rclone config if any step fails.
pub async fn connect(
    db: &Db,
    client: &Client,
    google: Credentials,
    display_name: &str,
    cancel: &Notify,
) -> Result<Account> {
    let name = validate_name(db, display_name)?;
    let remote = format!("gd_{}", random::hex::<4>()?);

    let result = match authorize(client, &remote, google, cancel).await {
        Ok(()) => db.insert_account(name, &remote, PROVIDER),
        Err(error) => Err(error),
    };
    if result.is_err() {
        if let Err(error) = client.delete_remote(&remote).await {
            log::warn!("could not remove unused remote {remote}: {error}");
        }
    }
    result
}

async fn authorize(
    client: &Client,
    remote: &str,
    google: Credentials,
    cancel: &Notify,
) -> Result<()> {
    let params = json!({
        "name": remote,
        "type": "drive",
        "parameters": {
            "client_id": google.id,
            "client_secret": google.secret,
            "scope": "drive",
        },
    });
    let job = client.start_job("config/create", params).await?;
    let deadline = Instant::now() + SIGN_IN_TIMEOUT;

    loop {
        tokio::select! {
            () = cancel.notified() => {
                client.stop_job(job).await?;
                return Err(Error::Cancelled);
            }
            () = sleep(POLL_INTERVAL) => {}
        }
        let status = client.job_status(job).await?;
        if status.finished {
            if status.success {
                break;
            }
            return Err(Error::Rclone(status.error));
        }
        if Instant::now() >= deadline {
            client.stop_job(job).await?;
            return Err(Error::Invalid(
                "Sign-in timed out. Please try again.".into(),
            ));
        }
    }

    // Prove the new token works before keeping the account.
    client
        .call::<Value>("operations/about", json!({ "fs": format!("{remote}:") }))
        .await?;
    Ok(())
}

fn validate_name<'a>(db: &Db, name: &'a str) -> Result<&'a str> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Error::Invalid("Give the account a name.".into()));
    }
    if name.chars().count() > MAX_NAME_LENGTH {
        return Err(Error::Invalid(format!(
            "Keep the name under {MAX_NAME_LENGTH} characters."
        )));
    }
    if db.account_name_taken(name)? {
        return Err(Error::Invalid(format!(
            "You already have an account called {name}."
        )));
    }
    Ok(name)
}
