//! The services a drive can be on.

use serde::Serialize;

use crate::error::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    #[serde(rename = "gdrive")]
    Google,
    Mega,
    Pcloud,
    Box,
    /// Several of the others, shown as one drive.
    Combined,
}

const ALL: [Provider; 5] = [
    Provider::Google,
    Provider::Mega,
    Provider::Pcloud,
    Provider::Box,
    Provider::Combined,
];

/// The largest file a free Box account takes.
const BOX_FREE_LIMIT: u64 = 250 * 1024 * 1024;

impl Provider {
    /// The word kept in the database, which the frontend also uses.
    pub fn key(self) -> &'static str {
        match self {
            Self::Google => "gdrive",
            Self::Mega => "mega",
            Self::Pcloud => "pcloud",
            Self::Box => "box",
            Self::Combined => "combined",
        }
    }

    pub fn from_key(key: &str) -> Result<Self> {
        ALL.into_iter()
            .find(|provider| provider.key() == key)
            .ok_or_else(|| Error::Invalid(format!("Binbo does not know the service {key}.")))
    }

    /// What rclone calls it.
    pub fn backend(self) -> &'static str {
        match self {
            Self::Google => "drive",
            Self::Mega => "mega",
            Self::Pcloud => "pcloud",
            Self::Box => "box",
            Self::Combined => "union",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Google => "Google Drive",
            Self::Mega => "MEGA",
            Self::Pcloud => "pCloud",
            Self::Box => "Box",
            Self::Combined => "Combined drive",
        }
    }

    /// Starts the name of its rclone remotes.
    pub fn prefix(self) -> &'static str {
        match self {
            Self::Google => "gd",
            Self::Mega => "mg",
            Self::Pcloud => "pc",
            Self::Box => "bx",
            Self::Combined => "cb",
        }
    }

    /// A file larger than this may be refused, depending on the plan.
    pub fn file_limit(self) -> Option<u64> {
        (self == Self::Box).then_some(BOX_FREE_LIMIT)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_leads_back_to_its_provider() {
        for provider in ALL {
            assert_eq!(Provider::from_key(provider.key()).unwrap(), provider);
            // The frontend gets the same word.
            assert_eq!(
                serde_json::to_value(provider).unwrap(),
                serde_json::Value::from(provider.key())
            );
        }
        assert!(Provider::from_key("floppy").is_err());
    }
}
