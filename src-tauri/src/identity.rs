//! Whose account a drive is signed in to. rclone cannot say, so the service is asked.

use std::time::Duration;

use serde_json::Value;

use crate::{
    error::{Error, Result},
    provider::Provider,
};

const TIMEOUT: Duration = Duration::from_secs(30);
const GOOGLE: &str = "https://www.googleapis.com/drive/v3/about?fields=user(emailAddress)";
const BOX: &str = "https://api.box.com/2.0/users/me?fields=login";

/// pCloud keeps an account in one of two regions, and only that one knows it.
pub const PCLOUD_US: &str = "api.pcloud.com";
pub const PCLOUD_EU: &str = "eapi.pcloud.com";

/// The address behind an access token. `europe` picks the pCloud region.
pub async fn email(provider: Provider, access_token: &str, europe: bool) -> Result<String> {
    let name = provider.name();
    let failed =
        |error: reqwest::Error| Error::Invalid(format!("{name} did not name the account: {error}"));
    let unnamed = || Error::Invalid(format!("{name} did not name the account."));
    let host = if europe { PCLOUD_EU } else { PCLOUD_US };
    let (url, field) = match provider {
        Provider::Google => (GOOGLE.to_owned(), "/user/emailAddress"),
        Provider::Box => (BOX.to_owned(), "/login"),
        Provider::Pcloud => (format!("https://{host}/userinfo"), "/email"),
        Provider::Mega | Provider::Combined => return Err(unnamed()),
    };
    let answer: Value = reqwest::Client::builder()
        .timeout(TIMEOUT)
        .build()
        .map_err(failed)?
        .get(url)
        .bearer_auth(access_token)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(failed)?
        .json()
        .await
        .map_err(failed)?;
    answer
        .pointer(field)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(unnamed)
}
