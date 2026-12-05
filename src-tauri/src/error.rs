use serde::{Serialize, Serializer};

use crate::problem;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Invalid(String),
    #[error("The sync engine is not running.")]
    EngineUnavailable,
    #[error("rclone: {}", problem::redact(.0))]
    Rclone(String),
    #[error("Sign-in was cancelled.")]
    Cancelled,
    #[error("Credential store: {0}")]
    Secret(String),
    #[error("Database: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("Could not reach the sync engine: {0}")]
    Http(#[from] reqwest::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    /// What the user is told, with the cause spelled out where it is recognised.
    /// `Display` keeps the engine's own words, for the log.
    pub fn user_message(&self) -> String {
        let explanation = match self {
            Error::Rclone(message) => problem::explain(message),
            Error::Http(error) if error.is_timeout() => {
                Some("The sync engine took too long to answer. Try again.")
            }
            Error::Http(_) => Some("Binbo lost contact with the sync engine. Try again."),
            _ => None,
        };
        explanation.map_or_else(|| self.to_string(), str::to_owned)
    }
}

// The frontend only needs the message.
impl Serialize for Error {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.user_message())
    }
}
