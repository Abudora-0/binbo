use std::time::Duration;

use serde_json::{json, Value};
use tokio::{
    sync::Notify,
    time::{sleep, Instant},
};

use crate::{
    db::{Account, Db},
    error::{Error, Result},
    google::{self, Credentials},
    random,
    rclone::{client::Client, engine::Engine},
};

const PROVIDER: &str = "gdrive";
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(5 * 60);
const POLL_INTERVAL: Duration = Duration::from_millis(500);
/// How long to wait for rclone to announce a sign-in that is being given up.
const LINK_ATTEMPTS: u32 = 10;
const MAX_NAME_LENGTH: usize = 40;

/// Runs rclone's browser sign-in and records the account once Drive answers.
/// Nothing is left in the rclone config if any step fails.
pub async fn connect(
    db: &Db,
    engine: &Engine,
    google: Credentials,
    display_name: &str,
    cancel: &Notify,
) -> Result<Account> {
    let name = validate_name(db, display_name, None)?;
    let remote = format!("gd_{}", random::hex::<4>()?);
    let client = engine.client()?;

    let params = json!({
        "name": remote,
        "type": "drive",
        "parameters": {
            "client_id": google.id,
            "client_secret": google.secret,
            "scope": "drive",
        },
    });
    let signed_in = async {
        sign_in(engine, &client, "config/create", params, cancel).await?;
        // Prove the new token works before keeping the account.
        prove(&client, &remote).await
    };
    let result = match signed_in.await {
        Ok(()) => db.insert_account(name, &remote, PROVIDER),
        Err(error) => Err(error),
    };
    match result {
        // The address is only a label, so the account is kept without it.
        Ok(account) => Ok(identify(db, &client, account.id)
            .await
            .unwrap_or_else(|error| {
                log::warn!("{error}");
                account
            })),
        Err(error) => {
            if let Err(error) = client.delete_remote(&remote).await {
                log::warn!("could not remove unused remote {remote}: {error}");
            }
            Err(error)
        }
    }
}

/// Asks Google which account a drive is signed in to, and remembers the answer.
pub async fn identify(db: &Db, client: &Client, id: i64) -> Result<Account> {
    let remote = find(db, id)?.rclone_remote_name;
    // Has rclone renew the token first, if it has run out.
    prove(client, &remote).await?;
    let config: Value = client.call("config/get", json!({ "name": remote })).await?;
    let token = access_token(&config)
        .ok_or_else(|| Error::Invalid("This drive has no sign-in yet.".into()))?;
    let email = google::account_email(&token).await?;
    db.set_account_email(id, Some(&email))?;
    find(db, id)
}

/// rclone keeps the token as JSON inside the remote's settings.
fn access_token(config: &Value) -> Option<String> {
    let token: Value = serde_json::from_str(config["token"].as_str()?).ok()?;
    token["access_token"].as_str().map(str::to_owned)
}

/// Signs an existing account in again, so its pairs and history stay. If Google
/// is never answered, the account is left as it was.
pub async fn reconnect(
    db: &Db,
    engine: &Engine,
    google: Credentials,
    id: i64,
    cancel: &Notify,
) -> Result<()> {
    let remote = find(db, id)?.rclone_remote_name;
    let client = engine.client()?;
    let before: Value = client.call("config/get", json!({ "name": remote })).await?;

    let params = json!({
        "name": remote,
        "parameters": { "client_id": google.id, "client_secret": google.secret },
    });
    let signed_in = sign_in(engine, &client, "config/update", params, cancel).await;
    if signed_in.is_err() {
        // rclone saves the client before Google answers, and the old token needs the old one.
        let restore = json!({
            "name": remote,
            "parameters": {
                "client_id": before["client_id"],
                "client_secret": before["client_secret"],
                "config_refresh_token": "false",
            },
        });
        if let Err(error) = client.call::<Value>("config/update", restore).await {
            log::warn!("could not restore the settings of {remote}: {error}");
        }
    }
    // rclone keeps the connections it has opened, with the token they started with.
    client.call::<Value>("fscache/clear", json!({})).await?;
    signed_in
}

/// Checks that Drive answers for this account.
pub async fn check(db: &Db, client: &Client, id: i64) -> Result<()> {
    prove(client, &find(db, id)?.rclone_remote_name).await
}

async fn prove(client: &Client, remote: &str) -> Result<()> {
    client
        .call::<Value>("operations/about", json!({ "fs": format!("{remote}:") }))
        .await?;
    Ok(())
}

/// Runs a config call that waits for the user to sign in with Google.
async fn sign_in(
    engine: &Engine,
    client: &Client,
    method: &str,
    params: Value,
    cancel: &Notify,
) -> Result<()> {
    let job = client.start_job(method, params).await?;
    let deadline = Instant::now() + SIGN_IN_TIMEOUT;

    loop {
        tokio::select! {
            () = cancel.notified() => {
                abandon(engine, client, job).await;
                return Err(Error::Cancelled);
            }
            () = sleep(POLL_INTERVAL) => {}
        }
        let status = client.job_status(job).await?;
        if status.finished {
            return match status.success {
                true => Ok(()),
                false => Err(Error::Rclone(status.error)),
            };
        }
        if Instant::now() >= deadline {
            abandon(engine, client, job).await;
            return Err(Error::Invalid(
                "Sign-in timed out. Please try again.".into(),
            ));
        }
    }
}

/// Gives up on a sign-in. Stopping the job leaves rclone listening for Google,
/// which would block every later sign-in, so the listener is told it was refused.
async fn abandon(engine: &Engine, client: &Client, job: u64) {
    for _ in 0..LINK_ATTEMPTS {
        if let Some(link) = engine.sign_in_link() {
            if let Err(error) = client.refuse_sign_in(&link).await {
                log::warn!("could not close the sign-in listener: {error}");
            }
            break;
        }
        sleep(POLL_INTERVAL).await;
    }
    // Fails when the refusal already ended the job.
    if let Err(error) = client.stop_job(job).await {
        log::debug!("the sign-in job had already ended: {error}");
    }
}

pub fn find(db: &Db, id: i64) -> Result<Account> {
    db.account(id)?
        .ok_or_else(|| Error::Invalid("That account no longer exists.".into()))
}

pub fn rename(db: &Db, id: i64, display_name: &str) -> Result<()> {
    find(db, id)?;
    let name = validate_name(db, display_name, Some(id))?;
    db.rename_account(id, name)
}

/// Forgets the account on this PC. Nothing in Drive is touched.
pub async fn remove(db: &Db, client: &Client, id: i64) -> Result<()> {
    let account = find(db, id)?;
    // The token goes first: if that fails, the account stays visible and can be retried.
    client.delete_remote(&account.rclone_remote_name).await?;
    db.delete_account(id)
}

fn validate_name<'a>(db: &Db, name: &'a str, renaming: Option<i64>) -> Result<&'a str> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Error::Invalid("Give the account a name.".into()));
    }
    if name.chars().count() > MAX_NAME_LENGTH {
        return Err(Error::Invalid(format!(
            "Keep the name under {MAX_NAME_LENGTH} characters."
        )));
    }
    if db.account_name_taken(name, renaming)? {
        return Err(Error::Invalid(format!(
            "You already have an account called {name}."
        )));
    }
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_token_rclone_keeps() {
        let config =
            json!({ "token": r#"{"access_token":"abc","expiry":"2026-01-01T00:00:00Z"}"# });
        assert_eq!(access_token(&config).as_deref(), Some("abc"));
        assert_eq!(access_token(&json!({ "type": "drive" })), None);
    }
}
