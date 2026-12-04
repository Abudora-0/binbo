use serde::{Serialize, Serializer};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Invalid(String),
    #[error("The sync engine is not running.")]
    EngineUnavailable,
    #[error("rclone: {0}")]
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

// The frontend only needs the message.
impl Serialize for Error {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}
