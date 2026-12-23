//! What is in the trash of a drive. rclone cannot list it, so the service is asked
//! directly, where it lets an app do that.

use serde::Serialize;
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

use crate::{
    accounts,
    combined::{Missing, Row},
    db::Account,
    error::{Error, Result},
    google::{Change, TrashedFile},
    koofr::TrashFile,
    provider::Provider,
    rclone::client::{Client, Entry},
};

const GOOGLE_NATIVE: &str = "application/vnd.google-apps.";
const GOOGLE_FOLDER: &str = "application/vnd.google-apps.folder";

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Trash {
    pub entries: Vec<Row>,
    pub missing: Vec<Missing>,
    /// Drives whose trash can only be seen on the service's own site.
    pub elsewhere: Vec<i64>,
    /// There is more in the trash than Binbo reads.
    pub partial: bool,
}

/// The trash of every drive in `holders`, each in the order its service gives.
pub async fn list(client: &Client, holders: Vec<Account>) -> Result<Trash> {
    let mut trash = Trash::default();
    let mut asked = Vec::new();
    for holder in holders {
        match holder.provider {
            Provider::Google | Provider::Koofr => {
                let client = client.clone();
                let id = holder.id;
                asked.push((
                    id,
                    tokio::spawn(async move { read(&client, &holder).await }),
                ));
            }
            _ => trash.elsewhere.push(holder.id),
        }
    }

    let mut failure = None;
    for (id, answer) in asked {
        let answer = answer
            .await
            .unwrap_or_else(|error| Err(Error::Invalid(error.to_string())));
        match answer {
            Ok((entries, partial)) => {
                trash.partial |= partial;
                trash.entries.extend(entries.into_iter().map(|entry| Row {
                    entry,
                    drives: vec![id],
                }));
            }
            Err(error) => {
                trash.missing.push(Missing {
                    account_id: id,
                    reason: error.user_message(),
                });
                failure = Some(error);
            }
        }
    }
    match failure {
        // With nothing else to show, the reason is worth more than an empty list.
        Some(error) if trash.entries.is_empty() && trash.missing.len() == 1 => Err(error),
        _ => Ok(trash),
    }
}

async fn read(client: &Client, account: &Account) -> Result<(Vec<Entry>, bool)> {
    let remote = &account.rclone_remote_name;
    if account.provider == Provider::Koofr {
        let (files, partial) = accounts::koofr(client, remote).await?.trash().await?;
        Ok((files.into_iter().map(from_koofr).collect(), partial))
    } else {
        let (files, partial) = accounts::google_trash(client, remote).await?;
        Ok((files.into_iter().map(from_google).collect(), partial))
    }
}

/// Puts one item back where it was. `item` is the id it was listed with.
pub async fn restore(client: &Client, account: &Account, item: &str) -> Result<()> {
    let remote = &account.rclone_remote_name;
    match account.provider {
        Provider::Google => {
            accounts::change_google_file(client, remote, item, &Change::Restore).await
        }
        Provider::Koofr => accounts::koofr(client, remote).await?.restore(item).await,
        _ => Err(Error::Invalid(format!(
            "Binbo cannot reach the trash of {}. Open it on their site.",
            account.provider.name()
        ))),
    }
}

fn from_google(file: TrashedFile) -> Entry {
    let is_dir = file.mime_type == GOOGLE_FOLDER;
    let native = !is_dir && file.mime_type.starts_with(GOOGLE_NATIVE);
    // Listed the way rclone lists them, with the ending they would be exported to.
    let ending = match file.mime_type.strip_prefix(GOOGLE_NATIVE) {
        _ if !native => "",
        Some("document") => ".docx",
        Some("spreadsheet") => ".xlsx",
        Some("presentation") => ".pptx",
        _ => ".url",
    };
    // Google gives its own documents a size too, but they have none to download.
    let size = file
        .size
        .filter(|_| !native)
        .and_then(|size| size.parse().ok());
    Entry {
        path: String::new(),
        name: file.name + ending,
        size: size.unwrap_or(-1),
        mod_time: file.modified_time.unwrap_or_default(),
        mime_type: file.mime_type,
        id: Some(file.id),
        is_dir,
    }
}

fn from_koofr(file: TrashFile) -> Entry {
    let deleted = OffsetDateTime::from_unix_timestamp(file.deleted / 1000)
        .ok()
        .and_then(|when| when.format(&Rfc3339).ok());
    Entry {
        id: Some(file.key()),
        path: String::new(),
        name: file.name,
        size: file.size.max(0),
        mime_type: file.content_type,
        mod_time: deleted.unwrap_or_default(),
        is_dir: false,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn lists_google_files_the_way_rclone_does() {
        let entry = |mime: &str, size: Option<&str>| {
            from_google(
                serde_json::from_value(json!({
                    "id": "abc", "name": "Plan v1.2", "mimeType": mime, "size": size,
                    "modifiedTime": "2026-12-01T10:00:00.000Z", "explicitlyTrashed": true,
                }))
                .unwrap(),
            )
        };
        let document = entry("application/vnd.google-apps.document", Some("1024"));
        assert_eq!(document.name, "Plan v1.2.docx");
        // Size -1 is what marks a file that only opens at Google.
        assert_eq!(document.size, -1);
        let folder = entry(GOOGLE_FOLDER, None);
        assert!(folder.is_dir && folder.name == "Plan v1.2");
        let plain = entry("application/pdf", Some("2048"));
        assert_eq!((plain.name.as_str(), plain.size), ("Plan v1.2", 2048));
    }

    #[test]
    fn dates_koofr_files_by_when_they_were_deleted() {
        let file = serde_json::from_value(json!({
            "mountId": "m1", "path": "/a.txt", "name": "a.txt",
            "deleted": 1_766_448_000_000_i64, "size": 5, "contentType": "text/plain",
        }))
        .unwrap();
        let entry = from_koofr(file);
        assert_eq!(entry.mod_time, "2025-12-23T00:00:00Z");
        assert_eq!(entry.id.as_deref(), Some("m1:/a.txt"));
    }
}
