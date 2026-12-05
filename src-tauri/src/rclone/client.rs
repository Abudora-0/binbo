use std::time::Duration;

use reqwest::header::{CONTENT_RANGE, RANGE};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::{Error, Result};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);

/// Authenticated connection to one running rclone RC server.
#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    base: String,
    user: String,
    password: String,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all(deserialize = "PascalCase", serialize = "camelCase"))]
pub struct Entry {
    /// The Drive file id.
    #[serde(rename(deserialize = "ID"), default)]
    pub id: Option<String>,
    pub path: String,
    pub name: String,
    /// -1 when Drive reports no size, as for Google-native files.
    pub size: i64,
    #[serde(default)]
    pub mime_type: String,
    pub mod_time: String,
    pub is_dir: bool,
}

/// A stretch of one file.
pub struct Part {
    pub bytes: Vec<u8>,
    /// The size of the whole file, when rclone says.
    pub total: Option<u64>,
}

#[derive(Debug, Deserialize)]
pub struct JobStatus {
    pub finished: bool,
    pub success: bool,
    #[serde(default)]
    pub error: String,
}

impl Client {
    pub fn new(base: String, user: String, password: String) -> Result<Self> {
        let http = reqwest::Client::builder()
            .no_proxy()
            .timeout(REQUEST_TIMEOUT)
            .build()?;
        Ok(Self {
            http,
            base,
            user,
            password,
        })
    }

    pub async fn call<T: DeserializeOwned>(&self, method: &str, params: Value) -> Result<T> {
        let response = self
            .http
            .post(format!("{}{method}", self.base))
            .basic_auth(&self.user, Some(&self.password))
            .json(&params)
            .send()
            .await?;

        let status = response.status();
        if status.is_success() {
            return Ok(response.json().await?);
        }
        let message = response
            .json::<Value>()
            .await
            .ok()
            .and_then(|body| body["error"].as_str().map(str::to_owned))
            .unwrap_or_else(|| format!("{method} failed with {status}"));
        Err(Error::Rclone(message))
    }

    /// Reads a file through rclone's own file server, from byte `start` and for at
    /// most `limit` bytes.
    pub async fn read(&self, fs: &str, path: &str, start: u64, limit: u64) -> Result<Part> {
        let mut url =
            reqwest::Url::parse(&self.base).map_err(|error| Error::Rclone(error.to_string()))?;
        if let Ok(mut segments) = url.path_segments_mut() {
            segments
                .pop_if_empty()
                .push(&format!("[{fs}]"))
                .extend(path.split('/'));
        }
        let mut request = self
            .http
            .get(url)
            .basic_auth(&self.user, Some(&self.password));
        if start > 0 {
            request = request.header(RANGE, format!("bytes={start}-"));
        }

        let mut response = request.send().await?;
        let status = response.status();
        if !status.is_success() {
            let message = response
                .json::<Value>()
                .await
                .ok()
                .and_then(|body| body["error"].as_str().map(str::to_owned))
                .unwrap_or_else(|| format!("reading the file failed with {status}"));
            return Err(Error::Rclone(message));
        }
        let total = if start > 0 {
            response
                .headers()
                .get(CONTENT_RANGE)
                .and_then(|value| value.to_str().ok()?.rsplit_once('/')?.1.parse().ok())
        } else {
            response.content_length()
        };

        // The rest of a long file is left unread, which ends the request.
        let limit = usize::try_from(limit).unwrap_or(usize::MAX);
        let mut bytes = Vec::new();
        while bytes.len() < limit {
            let Some(chunk) = response.chunk().await? else {
                break;
            };
            bytes.extend_from_slice(&chunk);
        }
        bytes.truncate(limit);
        Ok(Part { bytes, total })
    }

    pub async fn version(&self) -> Result<String> {
        let reply: Value = self.call("core/version", json!({})).await?;
        Ok(reply["version"].as_str().unwrap_or_default().to_owned())
    }

    pub async fn list(&self, fs: &str, path: &str) -> Result<Vec<Entry>> {
        #[derive(Deserialize)]
        struct Reply {
            list: Vec<Entry>,
        }
        let reply: Reply = self
            .call("operations/list", json!({ "fs": fs, "remote": path }))
            .await?;
        Ok(reply.list)
    }

    /// Starts a long-running call and returns its job id.
    pub async fn start_job(&self, method: &str, mut params: Value) -> Result<u64> {
        #[derive(Deserialize)]
        struct Reply {
            jobid: u64,
        }
        params["_async"] = Value::Bool(true);
        let reply: Reply = self.call(method, params).await?;
        Ok(reply.jobid)
    }

    pub async fn job_status(&self, job: u64) -> Result<JobStatus> {
        self.call("job/status", json!({ "jobid": job })).await
    }

    pub async fn stop_job(&self, job: u64) -> Result<()> {
        self.call::<Value>("job/stop", json!({ "jobid": job }))
            .await?;
        Ok(())
    }

    /// Answers rclone's sign-in listener as Google does after a refusal, which closes it.
    pub async fn refuse_sign_in(&self, link: &str) -> Result<()> {
        let refusal = link.replacen("/auth?", "/?error=access_denied&", 1);
        match self.http.get(refusal).send().await {
            Err(error) if error.is_connect() => Err(error.into()),
            // The listener may close before it has finished replying.
            _ => Ok(()),
        }
    }

    /// Caps uploads for the whole engine, in MB per second. 0 lifts the cap.
    pub async fn limit_uploads(&self, megabytes: u64) -> Result<()> {
        let rate = match megabytes {
            0 => "off".to_owned(),
            limit => format!("{limit}M:off"),
        };
        self.call::<Value>("core/bwlimit", json!({ "rate": rate }))
            .await?;
        Ok(())
    }

    pub async fn delete_remote(&self, name: &str) -> Result<()> {
        self.call::<Value>("config/delete", json!({ "name": name }))
            .await?;
        Ok(())
    }
}
