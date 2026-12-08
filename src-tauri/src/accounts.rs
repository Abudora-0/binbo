use serde_json::{json, Value};

use crate::{
    db::{Account, Db},
    error::{Error, Result},
    google::{self, Change, Credentials},
    random,
    rclone::{
        client::{Client, Part},
        engine::Engine,
    },
    sign_in::{self, View},
};

const PROVIDER: &str = "gdrive";
const MAX_NAME_LENGTH: usize = 40;

/// Signs in with Google and records the account once Drive answers.
/// Nothing is left in the rclone config if any step fails.
pub async fn connect(
    db: &Db,
    engine: &Engine,
    google: Credentials,
    display_name: &str,
    view: &View<'_>,
) -> Result<Account> {
    let name = validate_name(db, display_name, None)?;
    let remote = format!("gd_{}", random::hex::<4>()?);
    let token = sign_in::authorize(engine, &google.id, &google.secret, view).await?;
    let client = engine.client()?;

    let params = json!({
        "name": remote,
        "type": "drive",
        "parameters": {
            "client_id": google.id,
            "client_secret": google.secret,
            "scope": "drive",
            "token": token,
            // The token is fresh, so rclone must not start a sign-in of its own.
            "config_refresh_token": "false",
        },
    });
    let signed_in = async {
        client.call::<Value>("config/create", params).await?;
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
    let email = google::account_email(&token(client, &remote).await?).await?;
    db.set_account_email(id, Some(&email))?;
    find(db, id)
}

/// Part of a file picked by its Drive id. rclone only knows paths, which cannot
/// tell apart two files with one name.
pub async fn read_file(
    db: &Db,
    client: &Client,
    id: i64,
    file: &str,
    start: u64,
    limit: u64,
) -> Result<Part> {
    let remote = find(db, id)?.rclone_remote_name;
    let first = google::read_file(&token(client, &remote).await?, file, start, limit).await?;
    if let Some(part) = first {
        return Ok(part);
    }
    // The token has run out. Asking Drive anything makes rclone renew it.
    prove(client, &remote).await?;
    google::read_file(&token(client, &remote).await?, file, start, limit)
        .await?
        .ok_or_else(signed_out)
}

/// Changes an item picked by its Drive id, for a name rclone's paths cannot tell apart.
pub async fn change_file(
    db: &Db,
    client: &Client,
    id: i64,
    file: &str,
    change: &Change,
) -> Result<()> {
    let remote = find(db, id)?.rclone_remote_name;
    if google::change_file(&token(client, &remote).await?, file, change)
        .await?
        .is_none()
    {
        prove(client, &remote).await?;
        google::change_file(&token(client, &remote).await?, file, change)
            .await?
            .ok_or_else(signed_out)?;
    }
    // rclone remembers which id each path led to, and that just changed behind its back.
    client.call::<Value>("fscache/clear", json!({})).await?;
    Ok(())
}

fn signed_out() -> Error {
    Error::Invalid("Google no longer accepts this sign-in. Reconnect the drive.".into())
}

async fn token(client: &Client, remote: &str) -> Result<String> {
    let config: Value = client.call("config/get", json!({ "name": remote })).await?;
    access_token(&config).ok_or_else(|| Error::Invalid("This drive has no sign-in yet.".into()))
}

/// rclone keeps the token as JSON inside the remote's settings.
fn access_token(config: &Value) -> Option<String> {
    let token: Value = serde_json::from_str(config["token"].as_str()?).ok()?;
    token["access_token"].as_str().map(str::to_owned)
}

/// Signs an existing account in again, so its pairs and history stay. Nothing is
/// changed unless Google hands over a new token.
pub async fn reconnect(
    db: &Db,
    engine: &Engine,
    google: Credentials,
    id: i64,
    view: &View<'_>,
) -> Result<()> {
    let remote = find(db, id)?.rclone_remote_name;
    let token = sign_in::authorize(engine, &google.id, &google.secret, view).await?;
    let client = engine.client()?;

    let params = json!({
        "name": remote,
        "parameters": {
            "client_id": google.id,
            "client_secret": google.secret,
            "token": token,
            "config_refresh_token": "false",
        },
    });
    client.call::<Value>("config/update", params).await?;
    // rclone keeps the connections it has opened, with the token they started with.
    client.call::<Value>("fscache/clear", json!({})).await?;
    Ok(())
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
