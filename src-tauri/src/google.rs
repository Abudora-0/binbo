//! The user's own Google OAuth client. The secret stays in the credential store;
//! the database only holds a reference to it.

use std::time::Duration;

use reqwest::{header::RANGE, StatusCode, Url};
use serde::Serialize;
use serde_json::{json, Value};

use crate::{
    db::Db,
    error::{Error, Result},
    platform,
    rclone::client::{read_part, Part},
};

const ID_SETTING: &str = "client_id";
const SECRET_REFERENCE_SETTING: &str = "client_secret_ref";
const SECRET_KEY: &str = "google-client-secret";
const ID_SUFFIX: &str = ".apps.googleusercontent.com";
const ABOUT_URL: &str = "https://www.googleapis.com/drive/v3/about?fields=user(emailAddress)";
const ABOUT_TIMEOUT: Duration = Duration::from_secs(30);
const FILES_URL: &str = "https://www.googleapis.com/drive/v3/files";
const FILE_TIMEOUT: Duration = Duration::from_secs(120);

pub struct Credentials {
    pub id: String,
    pub secret: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub client_id: Option<String>,
    pub has_secret: bool,
}

pub fn summary(db: &Db) -> Result<Summary> {
    Ok(Summary {
        client_id: db.setting(ID_SETTING)?,
        has_secret: secret(db)?.is_some(),
    })
}

/// Pass no secret to keep the one already stored.
pub fn save(db: &Db, id: &str, new_secret: Option<&str>) -> Result<()> {
    let id = validate_id(id)?;
    match new_secret.map(str::trim).filter(|value| !value.is_empty()) {
        Some(value) => {
            platform::current().write_secret(SECRET_KEY, value)?;
            db.set_setting(SECRET_REFERENCE_SETTING, SECRET_KEY)?;
        }
        None if secret(db)?.is_none() => {
            return Err(Error::Invalid("Enter the client secret.".into()));
        }
        None => {}
    }
    db.set_setting(ID_SETTING, id)
}

pub fn credentials(db: &Db) -> Result<Credentials> {
    match (db.setting(ID_SETTING)?, secret(db)?) {
        (Some(id), Some(secret)) => Ok(Credentials { id, secret }),
        _ => Err(Error::Invalid(
            "Add your Google client ID and secret first.".into(),
        )),
    }
}

/// The address of the Google account a Drive token belongs to. rclone cannot say.
pub async fn account_email(access_token: &str) -> Result<String> {
    let failed =
        |error: reqwest::Error| Error::Invalid(format!("Google did not name the account: {error}"));
    let answer: Value = reqwest::Client::builder()
        .timeout(ABOUT_TIMEOUT)
        .build()
        .map_err(failed)?
        .get(ABOUT_URL)
        .bearer_auth(access_token)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(failed)?
        .json()
        .await
        .map_err(failed)?;
    answer["user"]["emailAddress"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| Error::Invalid("Google did not name the account.".into()))
}

/// Part of one file picked by its Drive id. `None` when the token is no longer accepted.
pub async fn read_file(
    access_token: &str,
    file: &str,
    start: u64,
    limit: u64,
) -> Result<Option<Part>> {
    let failed =
        |error: reqwest::Error| Error::Invalid(format!("Google did not send the file: {error}"));
    let response = reqwest::Client::builder()
        .timeout(FILE_TIMEOUT)
        .build()
        .map_err(failed)?
        .get(file_url(file)?)
        .bearer_auth(access_token)
        // A range even from the start, so the reply names the whole size.
        .header(RANGE, format!("bytes={start}-"))
        .send()
        .await
        .map_err(failed)?;
    match response.status() {
        StatusCode::UNAUTHORIZED => Ok(None),
        // What an empty file answers to any range.
        StatusCode::RANGE_NOT_SATISFIABLE if start == 0 => Ok(Some(Part {
            bytes: Vec::new(),
            total: Some(0),
        })),
        _ => read_part(response.error_for_status().map_err(failed)?, limit)
            .await
            .map(Some),
    }
}

/// What to do to an item picked by its Drive id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Rename(String),
    /// Into the folder with this id, or the top of the drive.
    Move(Option<String>),
    Trash,
}

/// Changes one item picked by its Drive id. `None` when the token is no longer accepted.
pub async fn change_file(access_token: &str, file: &str, change: &Change) -> Result<Option<()>> {
    let failed =
        |error: reqwest::Error| Error::Invalid(format!("Google did not make the change: {error}"));
    let client = reqwest::Client::builder()
        .timeout(ABOUT_TIMEOUT)
        .build()
        .map_err(failed)?;
    // A shortcut is changed itself, not the file it points to.
    let id = file.rsplit('\t').next().unwrap_or_default();

    let mut url = item_url(id, "")?;
    let body = match change {
        Change::Rename(name) => json!({ "name": name }),
        Change::Trash => json!({ "trashed": true }),
        Change::Move(to) => {
            let Some(item) = fetch(&client, access_token, item_url(id, "fields=parents")?).await?
            else {
                return Ok(None);
            };
            let to = match to {
                Some(to) => to.clone(),
                None => {
                    let Some(root) =
                        fetch(&client, access_token, item_url("root", "fields=id")?).await?
                    else {
                        return Ok(None);
                    };
                    root["id"].as_str().unwrap_or_default().to_owned()
                }
            };
            let from: Vec<&str> = item["parents"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            url.query_pairs_mut()
                .append_pair("addParents", &to)
                .append_pair("removeParents", &from.join(","));
            json!({})
        }
    };
    let request = client.patch(url).bearer_auth(access_token).json(&body);
    let response = request.send().await.map_err(failed)?;
    if response.status() == StatusCode::UNAUTHORIZED {
        return Ok(None);
    }
    response.error_for_status().map_err(failed)?;
    Ok(Some(()))
}

async fn fetch(client: &reqwest::Client, access_token: &str, url: Url) -> Result<Option<Value>> {
    let failed = |error: reqwest::Error| Error::Invalid(format!("Google did not answer: {error}"));
    let response = client
        .get(url)
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(failed)?;
    if response.status() == StatusCode::UNAUTHORIZED {
        return Ok(None);
    }
    let value = response
        .error_for_status()
        .map_err(failed)?
        .json()
        .await
        .map_err(failed)?;
    Ok(Some(value))
}

fn file_url(file: &str) -> Result<Url> {
    // rclone writes a shortcut as two ids with a tab between, the file's first.
    item_url(file.split('\t').next().unwrap_or_default(), "alt=media")
}

/// Only a bare id goes into the address, never something that could change it.
fn item_url(id: &str, query: &str) -> Result<Url> {
    let plain = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_';
    let separator = if query.is_empty() { "" } else { "&" };
    let url = Url::parse(&format!(
        "{FILES_URL}/{id}?supportsAllDrives=true{separator}{query}"
    ));
    match url {
        Ok(url) if !id.is_empty() && id.bytes().all(plain) => Ok(url),
        _ => Err(Error::Invalid("That is not a Drive file.".into())),
    }
}

fn secret(db: &Db) -> Result<Option<String>> {
    match db.setting(SECRET_REFERENCE_SETTING)? {
        Some(reference) => platform::current().read_secret(&reference),
        None => Ok(None),
    }
}

fn validate_id(id: &str) -> Result<&str> {
    let id = id.trim();
    if id.len() > ID_SUFFIX.len() && id.ends_with(ID_SUFFIX) {
        Ok(id)
    } else {
        Err(Error::Invalid(format!(
            "A Google client ID ends with {ID_SUFFIX}"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_a_google_client_id() {
        let id = validate_id("  123-abc.apps.googleusercontent.com ").unwrap();
        assert_eq!(id, "123-abc.apps.googleusercontent.com");
    }

    #[test]
    fn asks_only_for_a_file_id() {
        let url = file_url("1a-B_c\tshortcut").unwrap();
        assert_eq!(url.path(), "/drive/v3/files/1a-B_c");
        assert!(file_url("").is_err());
        assert!(file_url("../about").is_err());
        assert!(file_url("abc?fields=x").is_err());
    }

    #[test]
    fn rejects_other_text() {
        assert!(validate_id("").is_err());
        assert!(validate_id(".apps.googleusercontent.com").is_err());
        assert!(validate_id("GOCSPX-secret").is_err());
    }
}
