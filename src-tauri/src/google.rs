//! The user's own Google OAuth client. The secret stays in the credential store;
//! the database only holds a reference to it.

use std::time::Duration;

use reqwest::{header::RANGE, StatusCode, Url};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{
    db::Db,
    error::{Error, Result},
    platform,
    rclone::client::{read_part, Part},
    web,
};

const ID_SETTING: &str = "client_id";
const SECRET_REFERENCE_SETTING: &str = "client_secret_ref";
const SECRET_KEY: &str = "google-client-secret";
const ID_SUFFIX: &str = ".apps.googleusercontent.com";
const CHANGE_TIMEOUT: Duration = Duration::from_secs(30);
const FILES_URL: &str = "https://www.googleapis.com/drive/v3/files";
const FILE_TIMEOUT: Duration = Duration::from_secs(120);
/// Enough for 20,000 items. A trashed folder's own files count too.
const MAX_TRASH_PAGES: usize = 20;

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

/// The page on Google's site for a file. Only a bare id goes into the address, never
/// something that could change it.
pub fn file_page(id: &str) -> Result<String> {
    let valid = !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !valid {
        return Err(Error::Invalid("That file has no link.".into()));
    }
    Ok(format!("https://drive.google.com/open?id={id}"))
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
    let response = web::client()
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
    /// Out of the trash, to where it was.
    Restore,
}

/// Changes one item picked by its Drive id. `None` when the token is no longer accepted.
pub async fn change_file(access_token: &str, file: &str, change: &Change) -> Result<Option<()>> {
    let failed =
        |error: reqwest::Error| Error::Invalid(format!("Google did not make the change: {error}"));
    let client = web::client()
        .timeout(CHANGE_TIMEOUT)
        .build()
        .map_err(failed)?;
    // A shortcut is changed itself, not the file it points to.
    let id = file.rsplit('\t').next().unwrap_or_default();

    let mut url = item_url(id, "")?;
    let body = match change {
        Change::Rename(name) => json!({ "name": name }),
        Change::Trash => json!({ "trashed": true }),
        Change::Restore => {
            url.query_pairs_mut().append_pair("fields", "trashed");
            json!({ "trashed": false })
        }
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
    let response = response.error_for_status().map_err(failed)?;
    if *change == Change::Restore {
        let item: Value = response.json().await.map_err(failed)?;
        if item["trashed"] == true {
            return Err(Error::Invalid(
                "The folder it was in is in the trash too. Restore that folder.".into(),
            ));
        }
    }
    Ok(Some(()))
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrashedFile {
    pub id: String,
    pub name: String,
    pub mime_type: String,
    /// Google sends it as text. Folders have none.
    pub size: Option<String>,
    /// Google does not say when a file in My Drive was put in the trash.
    pub modified_time: Option<String>,
    /// False for what only went along with its folder.
    #[serde(default)]
    explicitly_trashed: bool,
}

/// What the user put in the trash, and whether there is more than Binbo reads.
/// `None` when the token is no longer accepted.
pub async fn trash(access_token: &str) -> Result<Option<(Vec<TrashedFile>, bool)>> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Page {
        #[serde(default)]
        files: Vec<TrashedFile>,
        next_page_token: Option<String>,
    }

    let client = web::client()
        .timeout(CHANGE_TIMEOUT)
        .build()
        .map_err(|error| Error::Invalid(error.to_string()))?;
    let mut files = Vec::new();
    let mut next: Option<String> = None;
    for _ in 0..MAX_TRASH_PAGES {
        let url = trash_url(next.as_deref())?;
        let Some(page) = fetch(&client, access_token, url).await? else {
            return Ok(None);
        };
        let page: Page = serde_json::from_value(page)
            .map_err(|error| Error::Invalid(format!("Google sent an odd answer: {error}")))?;
        files.extend(
            page.files
                .into_iter()
                .filter(|file| file.explicitly_trashed),
        );
        next = page.next_page_token;
        if next.is_none() {
            return Ok(Some((files, false)));
        }
    }
    Ok(Some((files, true)))
}

fn trash_url(page: Option<&str>) -> Result<Url> {
    let fields = "nextPageToken,files(id,name,mimeType,size,modifiedTime,explicitlyTrashed)";
    let mut url = Url::parse(FILES_URL).map_err(|error| Error::Invalid(error.to_string()))?;
    url.query_pairs_mut()
        // Only the owner of a file can put it in the trash or take it out.
        .append_pair("q", "trashed = true and 'me' in owners")
        .append_pair("orderBy", "recency desc")
        .append_pair("pageSize", "1000")
        .append_pair("fields", fields)
        .extend_pairs(page.map(|page| ("pageToken", page)));
    Ok(url)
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
    fn asks_for_the_next_page_of_the_trash() {
        let value = |url: Url, name: &str| {
            url.query_pairs()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.into_owned())
        };
        assert_eq!(value(trash_url(None).unwrap(), "pageToken"), None);
        let next = trash_url(Some("a&b=c")).unwrap();
        assert_eq!(value(next, "pageToken").as_deref(), Some("a&b=c"));
    }

    #[test]
    fn rejects_other_text() {
        assert!(validate_id("").is_err());
        assert!(validate_id(".apps.googleusercontent.com").is_err());
        assert!(validate_id("GOCSPX-secret").is_err());
    }
}
