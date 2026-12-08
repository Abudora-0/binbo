//! Asks GitHub for the newest release. Only when the user presses the button.

use std::time::Duration;

use reqwest::header::{ACCEPT, USER_AGENT};
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

const LATEST_URL: &str = "https://api.github.com/repos/Abudora-0/binbo/releases/latest";
pub const RELEASES_PAGE: &str = "https://github.com/Abudora-0/binbo/releases/latest";
const TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Update {
    pub current: String,
    pub latest: String,
    pub newer: bool,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
}

pub async fn check(current: &str) -> Result<Update> {
    let failed = |error: reqwest::Error| {
        Error::Invalid(format!(
            "Could not check for updates. Check your connection. ({error})"
        ))
    };
    let release: Release = reqwest::Client::builder()
        .timeout(TIMEOUT)
        .build()
        .map_err(failed)?
        .get(LATEST_URL)
        // GitHub refuses requests without one. It names the app, nothing about the user.
        .header(USER_AGENT, "Binbo")
        .header(ACCEPT, "application/vnd.github+json")
        .send()
        .await
        .and_then(|response| response.error_for_status())
        .map_err(failed)?
        .json()
        .await
        .map_err(failed)?;
    let latest = release.tag_name.trim_start_matches('v').to_owned();
    Ok(Update {
        newer: is_newer(&latest, current),
        current: current.to_owned(),
        latest,
    })
}

/// Compares dotted version numbers part by part. Anything unreadable is never newer.
fn is_newer(latest: &str, current: &str) -> bool {
    let parts = |version: &str| -> Option<Vec<u64>> {
        version.split('.').map(|part| part.parse().ok()).collect()
    };
    match (parts(latest), parts(current)) {
        (Some(latest), Some(current)) => latest > current,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions_by_number() {
        assert!(is_newer("1.1.0", "1.0.0"));
        assert!(is_newer("1.10.0", "1.9.3"));
        assert!(is_newer("2.0", "1.9.9"));
        assert!(!is_newer("1.0.0", "1.0.0"));
        assert!(!is_newer("0.9.0", "1.0.0"));
        assert!(!is_newer("1.1.0-beta", "1.0.0"));
    }
}
