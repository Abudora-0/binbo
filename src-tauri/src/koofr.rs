//! Koofr's trash, which rclone has no way to reach.

use std::time::Duration;

use aes::{
    cipher::{KeyIvInit, StreamCipher},
    Aes256,
};
use base64::{prelude::BASE64_URL_SAFE_NO_PAD, Engine as _};
use ctr::Ctr128BE;
use reqwest::{RequestBuilder, StatusCode, Url};
use serde::{de::DeserializeOwned, Deserialize};
use serde_json::{json, Value};
use tokio::time::sleep;

use crate::error::{Error, Result};
use crate::{problem, web};

const SITE: &str = "https://app.koofr.net";
const TIMEOUT: Duration = Duration::from_secs(30);
const PAGE_SIZE: &str = "1000";
const MAX_PAGES: usize = 20;
/// Koofr puts a file back in its own time.
const RESTORE_CHECKS: usize = 10;
const RESTORE_PAUSE: Duration = Duration::from_millis(500);

/// The key rclone hides passwords with. It is the same everywhere and no secret.
const OBSCURE_KEY: [u8; 32] = [
    0x9c, 0x93, 0x5b, 0x48, 0x73, 0x0a, 0x55, 0x4d, 0x6b, 0xfd, 0x7c, 0x63, 0xc8, 0x86, 0xa9, 0x2b,
    0xd3, 0x90, 0x19, 0x8e, 0xb8, 0x12, 0x8a, 0xfb, 0xf4, 0xde, 0x16, 0x2b, 0x8b, 0x95, 0xf6, 0x38,
];

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrashFile {
    mount_id: String,
    path: String,
    pub name: String,
    /// In milliseconds since 1970.
    pub deleted: i64,
    pub size: i64,
    pub content_type: String,
}

impl TrashFile {
    /// Says which file it is when it is to be restored.
    pub fn key(&self) -> String {
        format!("{}:{}", self.mount_id, self.path)
    }
}

pub struct Koofr {
    http: reqwest::Client,
    site: String,
    user: String,
    password: String,
}

impl Koofr {
    /// Signs in with what rclone keeps for the drive.
    pub fn from_config(config: &Value) -> Result<Self> {
        let password = config["password"].as_str().and_then(reveal);
        match (config["user"].as_str(), password) {
            (Some(user), Some(password)) => Self::new(SITE, user, &password),
            _ => Err(signed_out()),
        }
    }

    fn new(site: &str, user: &str, password: &str) -> Result<Self> {
        let http = web::client().timeout(TIMEOUT).build().map_err(failed)?;
        Ok(Self {
            http,
            site: site.to_owned(),
            user: user.to_owned(),
            password: password.to_owned(),
        })
    }

    /// The files in the trash, latest first, and whether there are more than Binbo reads.
    pub async fn trash(&self) -> Result<(Vec<TrashFile>, bool)> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Page {
            files: Vec<TrashFile>,
            page_info: PageInfo,
        }
        #[derive(Deserialize)]
        struct PageInfo {
            cursor: Option<String>,
        }

        let mut files = Vec::new();
        let mut cursor: Option<String> = None;
        for _ in 0..MAX_PAGES {
            let mut url = self.url("trash")?;
            url.query_pairs_mut()
                .append_pair("pageSize", PAGE_SIZE)
                .append_pair("sortField", "deleted")
                .append_pair("sortDir", "desc")
                .extend_pairs(cursor.as_ref().map(|cursor| ("cursor", cursor)));
            let page: Page = self.send(self.http.get(url)).await?;
            files.extend(page.files);
            cursor = page.page_info.cursor.filter(|cursor| !cursor.is_empty());
            if cursor.is_none() {
                return Ok((files, false));
            }
        }
        Ok((files, true))
    }

    pub async fn restore(&self, key: &str) -> Result<()> {
        let (files, _) = self.trash().await?;
        let same = |file: &&TrashFile| file.key() == key;
        // Koofr takes an empty list to mean everything, so there has to be a file.
        let file = files.iter().find(same).ok_or_else(|| {
            Error::Invalid("That is no longer in the trash. Refresh and try again.".into())
        })?;
        let before = files.iter().filter(same).count();
        let wanted = json!({ "files": [{ "mountId": file.mount_id, "path": file.path }] });
        let request = self.http.post(self.url("trash/undelete")?).json(&wanted);
        self.send::<Value>(request).await?;

        for _ in 0..RESTORE_CHECKS {
            sleep(RESTORE_PAUSE).await;
            let (files, _) = self.trash().await?;
            if files.iter().filter(same).count() < before {
                return Ok(());
            }
        }
        Err(Error::Invalid(
            "Koofr has not put it back yet. Refresh in a minute to see.".into(),
        ))
    }

    fn url(&self, what: &str) -> Result<Url> {
        Url::parse(&format!("{}/api/v2.1/{what}", self.site))
            .map_err(|error| Error::Invalid(error.to_string()))
    }

    async fn send<T: DeserializeOwned>(&self, request: RequestBuilder) -> Result<T> {
        let response = request
            .basic_auth(&self.user, Some(&self.password))
            .send()
            .await
            .map_err(failed)?;
        if response.status() == StatusCode::UNAUTHORIZED {
            return Err(signed_out());
        }
        response
            .error_for_status()
            .map_err(failed)?
            .json()
            .await
            .map_err(failed)
    }
}

fn failed(error: reqwest::Error) -> Error {
    Error::Invalid(format!("Koofr did not answer: {}", error.without_url()))
}

fn signed_out() -> Error {
    Error::Invalid(format!(
        "Koofr no longer accepts this sign-in. {}",
        problem::RECONNECT
    ))
}

/// Undoes how rclone hides a password in its config.
fn reveal(obscured: &str) -> Option<String> {
    let bytes = BASE64_URL_SAFE_NO_PAD.decode(obscured).ok()?;
    let (iv, hidden) = bytes.split_at_checked(16)?;
    let mut text = hidden.to_vec();
    Ctr128BE::<Aes256>::new_from_slices(&OBSCURE_KEY, iv)
        .ok()?
        .apply_keystream(&mut text);
    String::from_utf8(text).ok()
}

#[cfg(test)]
mod tests {
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    use super::*;

    #[test]
    fn reveals_what_rclone_obscured() {
        // From `rclone obscure "app-pass 123"`.
        let obscured = "QnjtHeYZAyP1xuL6NNL8rnrTpsPicxkp6Zg7jQ";
        assert_eq!(reveal(obscured).as_deref(), Some("app-pass 123"));
        assert_eq!(reveal("short"), None);
    }

    /// Answers each request in turn, and returns what was asked.
    async fn answering(replies: Vec<String>) -> (Koofr, tokio::task::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let site = format!("http://{}", listener.local_addr().unwrap());
        let asked = tokio::spawn(async move {
            let mut asked = Vec::new();
            for reply in replies {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut request = String::new();
                // The headers and the body may come separately.
                while !request.contains("\r\n\r\n")
                    || (request.starts_with("POST") && !request.ends_with('}'))
                {
                    let mut bytes = [0; 4096];
                    let count = stream.read(&mut bytes).await.unwrap();
                    request.push_str(&String::from_utf8_lossy(&bytes[..count]));
                }
                let answer = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\
                     Content-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                    reply.len()
                );
                stream.write_all(answer.as_bytes()).await.unwrap();
                asked.push(request);
            }
            asked
        });
        (Koofr::new(&site, "someone", "secret").unwrap(), asked)
    }

    fn page(names: &[&str], cursor: Option<&str>) -> String {
        let files: Vec<Value> = names
            .iter()
            .map(|name| {
                json!({
                    "mountId": "m1", "path": format!("/Old/{name}"), "name": name,
                    "deleted": 1_797_000_000_000_i64, "size": 5, "contentType": "text/plain",
                    "versionId": "v1", "tags": {},
                })
            })
            .collect();
        json!({ "files": files, "mounts": {}, "retentionDays": 7, "pageInfo": { "cursor": cursor } })
            .to_string()
    }

    #[tokio::test]
    async fn reads_every_page_of_the_trash() {
        let replies = vec![page(&["a.txt"], Some("next one")), page(&["b.txt"], None)];
        let (koofr, asked) = answering(replies).await;
        let (files, more) = koofr.trash().await.unwrap();
        let names: Vec<&str> = files.iter().map(|file| file.name.as_str()).collect();
        assert_eq!((names, more), (vec!["a.txt", "b.txt"], false));
        let asked = asked.await.unwrap();
        assert!(asked[0].to_lowercase().contains("authorization: basic "));
        assert!(asked[1].contains("cursor=next+one"), "{}", asked[1]);
    }

    #[tokio::test]
    async fn restores_one_file_and_waits_for_it() {
        let job = json!({ "id": "j1" }).to_string();
        let both = page(&["a.txt", "b.txt"], None);
        let replies = vec![both.clone(), job, both, page(&["b.txt"], None)];
        let (koofr, asked) = answering(replies).await;
        koofr.restore("m1:/Old/a.txt").await.unwrap();
        let asked = asked.await.unwrap();
        assert!(asked[1].starts_with("POST /api/v2.1/trash/undelete "));
        assert!(
            asked[1].ends_with(r#"{"files":[{"mountId":"m1","path":"/Old/a.txt"}]}"#),
            "{}",
            asked[1]
        );
    }

    /// Nothing but the list may be asked for, as an empty request restores everything.
    #[tokio::test]
    async fn never_asks_to_restore_a_file_that_is_gone() {
        let (koofr, asked) = answering(vec![page(&["b.txt"], None)]).await;
        assert!(koofr.restore("m1:/Old/a.txt").await.is_err());
        assert_eq!(asked.await.unwrap().len(), 1);
    }
}
