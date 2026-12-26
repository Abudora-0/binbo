//! Whose Google account a drive is signed in to. rclone cannot say, so Google is asked.

use std::time::Duration;

use serde_json::Value;

use crate::error::{Error, Result};
use crate::web;

const TIMEOUT: Duration = Duration::from_secs(30);
const ABOUT: &str = "https://www.googleapis.com/drive/v3/about?fields=user(emailAddress)";

/// The address behind an access token.
pub async fn email(access_token: &str) -> Result<String> {
    let failed =
        |error: reqwest::Error| Error::Invalid(format!("Google did not name the account: {error}"));
    let answer: Value = web::client()
        .timeout(TIMEOUT)
        .build()
        .map_err(failed)?
        .get(ABOUT)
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
