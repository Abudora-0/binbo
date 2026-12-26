//! Turns engine messages into something safe to log and useful to read.

use std::{borrow::Cow, ops::Range};

use crate::error::Error;

const HIDDEN: &str = "(hidden)";

/// Google access tokens, refresh tokens and client secrets are recognisable on sight.
const CREDENTIAL_PREFIXES: [&str; 3] = ["ya29.", "1//", "GOCSPX-"];

const EXPIRED: &str = if cfg!(mobile) {
    "The sign-in for this drive has expired or was removed. \
     Reconnect it on your PC, then use Add from PC again."
} else {
    "The sign-in for this drive has expired or was removed. \
     Reconnect it on the Drives screen."
};
// Drives are only signed in on the PC.
const REJECTED: &str = if cfg!(mobile) {
    "The sign-in was rejected. Reconnect the drive on your PC, then use Add from PC again."
} else {
    "The sign-in was rejected. For a Google drive, check the client ID and secret \
     in Settings, then reconnect it."
};
/// The end of a message about a sign-in that a service turned down.
pub const RECONNECT: &str = if cfg!(mobile) {
    "Reconnect it on your PC, then use Add from PC again."
} else {
    "Reconnect the drive."
};
const DISK_FULL: &str = if cfg!(mobile) {
    "There is not enough space on this phone."
} else {
    "There is not enough space on this PC's disk."
};
const OFFLINE: &str = "Binbo could not reach the drive. Check your internet connection.";

/// Known causes, by what rclone or the service calls them. The first match wins, so a
/// network failure while renewing a token is not taken for an expired sign-in.
const CAUSES: &[(&[&str], &str)] = &[
    (
        &["access_denied"],
        "The sign-in was not completed. Try again and allow access.",
    ),
    (&["invalid_client", "unauthorized_client"], REJECTED),
    (
        &[
            "invalid_grant",
            "empty token found",
            "token expired and there's no refresh token",
        ],
        EXPIRED,
    ),
    (
        &[
            "storagequotaexceeded",
            "storage quota has been exceeded",
            "storage_limit_exceeded",
        ],
        "This drive is full. Free up space in it, then try again.",
    ),
    (
        &["over quota"],
        "This drive has reached its storage or transfer limit. Free up space, or try \
         again later.",
    ),
    (
        &["file_size_limit_exceeded"],
        "This file is larger than Box allows on your plan. A free account takes files \
         up to 250 MB.",
    ),
    (
        &["ratelimitexceeded", "rate_limit_exceeded", "got 429"],
        "The service is slowing requests down. Wait a few minutes, then try again.",
    ),
    (
        &[
            "no such host",
            "network is unreachable",
            "dial tcp",
            "tls handshake timeout",
        ],
        OFFLINE,
    ),
    (
        &["couldn't login"],
        "MEGA did not accept the sign-in. Check the email and password, and the code if \
         you use two-step sign-in. A new account has to be opened once at mega.nz first.",
    ),
    (
        &["invalid response status! got 401"],
        "Koofr did not accept the sign-in. Use your Koofr email with an app password, \
         which you make on Koofr's website. Your normal password does not work here.",
    ),
    (
        &[
            "invalid api key",
            "couldn't fetch token",
            "error 401",
            "invalid 'access_token' provided",
        ],
        EXPIRED,
    ),
    (
        &["not enough space on the disk", "no space left on device"],
        DISK_FULL,
    ),
];

/// A plain explanation of a failure whose cause is recognised.
pub fn explain(message: &str) -> Option<&'static str> {
    let lower = message.to_lowercase();
    CAUSES
        .iter()
        .find(|(signs, _)| signs.iter().any(|sign| lower.contains(sign)))
        .map(|(_, explanation)| *explanation)
}

/// Whether a listing failed only because the folder is not there.
pub fn is_missing_folder(error: &Error) -> bool {
    matches!(error, Error::Rclone(message) if message.contains("directory not found"))
}

/// What to show for a message from the engine.
pub fn describe(message: &str) -> String {
    match explain(message) {
        Some(explanation) => explanation.to_owned(),
        None => redact(message).into_owned(),
    }
}

/// Replaces anything that could be a credential and keeps the rest of the message.
pub fn redact(message: &str) -> Cow<'_, str> {
    let secrets: Vec<Range<usize>> = secrets(message);
    if secrets.is_empty() {
        return Cow::Borrowed(message);
    }
    let mut clean = String::with_capacity(message.len());
    let mut kept = 0;
    for secret in secrets {
        clean.push_str(&message[kept..secret.start]);
        clean.push_str(HIDDEN);
        kept = secret.end;
    }
    clean.push_str(&message[kept..]);
    Cow::Owned(clean)
}

fn secrets(message: &str) -> Vec<Range<usize>> {
    let is_word = |c: char| c.is_alphanumeric() || "._-/+~%".contains(c);
    let mut words = Vec::new();
    let mut start = None;
    for (at, c) in message.char_indices().chain([(message.len(), ' ')]) {
        match (is_word(c), start) {
            (true, None) => start = Some(at),
            (false, Some(from)) => {
                words.push(from..at);
                start = None;
            }
            _ => {}
        }
    }

    let mut found = Vec::new();
    let mut previous: Option<Range<usize>> = None;
    for word in words {
        let value = &message[word.clone()];
        let named = previous.as_ref().is_some_and(|key| {
            let between = &message[key.end..word.start];
            holds_credential(&message[key.clone()], between, value)
        });
        if named || CREDENTIAL_PREFIXES.iter().any(|p| value.starts_with(p)) {
            found.push(word.clone());
        }
        previous = Some(word);
    }
    found
}

/// Whether `value` is a credential, going by the word before it and what joins them.
fn holds_credential(key: &str, between: &str, value: &str) -> bool {
    let key = key.to_ascii_lowercase();
    if key == "bearer" || key == "basic" {
        return value.len() >= 8;
    }
    let secretive = [
        "token",
        "secret",
        "password",
        "authorization",
        "api_key",
        "apikey",
    ]
    .iter()
    .any(|word| key.contains(word));
    // `name=value` in a URL or a config file.
    if between.contains('=') {
        return secretive || key == "code" || key == "state";
    }
    // A quoted JSON value.
    if between.contains(':') && between.trim_end().ends_with('"') {
        return secretive;
    }
    secretive && value.len() >= 24 && value.chars().any(|c| c.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_credentials_and_keeps_the_reason() {
        for (message, secret) in [
            (r#"{"access_token":"ya29.a0AfB","expiry":"x"}"#, "a0AfB"),
            (r#"{"refresh_token":"abc123"}"#, "abc123"),
            ("GET /?state=Xy12abc&code=4/0AbCdEf", "Xy12abc"),
            ("GET /?state=Xy12abc&code=4/0AbCdEf", "0AbCdEf"),
            ("Authorization: Bearer abcdefgh12345", "abcdefgh12345"),
            ("client_secret=GOCSPX-abc123", "abc123"),
            ("renewing with 1//0gLongRefresh failed", "0gLongRefresh"),
            ("bad refresh_token abcdefghij1234567890klmnop", "abcdefghij"),
        ] {
            let clean = redact(message);
            assert!(!clean.contains(secret), "{clean}");
        }
        for message in [
            "couldn't fetch token: invalid_grant",
            "ERROR : disk full",
            "Error 403: The user's Drive storage quota has been exceeded.",
            "Get \"https://www.googleapis.com/drive/v3/files\": dial tcp: no such host",
        ] {
            assert_eq!(redact(message), message);
        }
    }

    #[test]
    fn names_the_cause_of_common_failures() {
        let expired = "couldn't fetch token: invalid_grant: maybe token expired?";
        assert_eq!(explain(expired), Some(EXPIRED));
        let offline = "couldn't fetch token: Post \"https://oauth2.googleapis.com/token\": \
                       dial tcp: lookup oauth2.googleapis.com: no such host";
        assert_eq!(explain(offline), Some(OFFLINE));
        assert!(explain("googleapi: Error 403: userRateLimitExceeded")
            .is_some_and(|text| text.contains("slowing")));
        let offline = "couldn't login: Post \"https://g.api.mega.co.nz/cs\": dial tcp: \
                       lookup g.api.mega.co.nz: no such host";
        assert_eq!(explain(offline), Some(OFFLINE));
        assert!(
            explain("couldn't login: Object (typically, node or user) not found")
                .is_some_and(|text| text.contains("MEGA"))
        );
        let refused = "Invalid response status! Got 401, expected [200]; headers: map[]";
        assert!(explain(refused).is_some_and(|text| text.contains("app password")));
        assert!(explain("Invalid response status! Got 429, expected [200]")
            .is_some_and(|text| text.contains("slowing")));
        assert_eq!(
            explain("getMasterKeys: response error: Invalid API key. invalid_params"),
            Some(EXPIRED)
        );
        assert!(explain("There is not enough space on the disk.").is_some());
        assert_eq!(explain("directory not found"), None);
        assert_eq!(describe("directory not found"), "directory not found");
    }
}
