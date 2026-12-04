//! The user's own Google OAuth client. The secret stays in the credential store;
//! the database only holds a reference to it.

use serde::Serialize;

use crate::{
    db::Db,
    error::{Error, Result},
    platform,
};

const ID_SETTING: &str = "client_id";
const SECRET_REFERENCE_SETTING: &str = "client_secret_ref";
const SECRET_KEY: &str = "google-client-secret";
const ID_SUFFIX: &str = ".apps.googleusercontent.com";

pub struct Credentials {
    pub id: String,
    pub secret: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub client_id: Option<String>,
    pub has_secret: bool,
}

pub fn summary(db: &Db) -> Result<Summary> {
    Ok(Summary {
        client_id: db.setting(ID_SETTING)?,
        has_secret: secret(db)?.is_some(),
    })
}

/// Pass no secret to keep the one already stored.
pub fn save(db: &Db, id: &str, new_secret: Option<&str>) -> Result<()> {
    let id = validate_id(id)?;
    match new_secret.map(str::trim).filter(|value| !value.is_empty()) {
        Some(value) => {
            platform::current().write_secret(SECRET_KEY, value)?;
            db.set_setting(SECRET_REFERENCE_SETTING, SECRET_KEY)?;
        }
        None if secret(db)?.is_none() => {
            return Err(Error::Invalid("Enter the client secret.".into()));
        }
        None => {}
    }
    db.set_setting(ID_SETTING, id)
}

pub fn credentials(db: &Db) -> Result<Credentials> {
    match (db.setting(ID_SETTING)?, secret(db)?) {
        (Some(id), Some(secret)) => Ok(Credentials { id, secret }),
        _ => Err(Error::Invalid(
            "Add your Google client ID and secret first.".into(),
        )),
    }
}

fn secret(db: &Db) -> Result<Option<String>> {
    match db.setting(SECRET_REFERENCE_SETTING)? {
        Some(reference) => platform::current().read_secret(&reference),
        None => Ok(None),
    }
}

fn validate_id(id: &str) -> Result<&str> {
    let id = id.trim();
    if id.len() > ID_SUFFIX.len() && id.ends_with(ID_SUFFIX) {
        Ok(id)
    } else {
        Err(Error::Invalid(format!(
            "A Google client ID ends with {ID_SUFFIX}"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_a_google_client_id() {
        let id = validate_id("  123-abc.apps.googleusercontent.com ").unwrap();
        assert_eq!(id, "123-abc.apps.googleusercontent.com");
    }

    #[test]
    fn rejects_other_text() {
        assert!(validate_id("").is_err());
        assert!(validate_id(".apps.googleusercontent.com").is_err());
        assert!(validate_id("GOCSPX-secret").is_err());
    }
}
