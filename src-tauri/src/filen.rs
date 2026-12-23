//! Signing in to Filen. rclone only takes an API key, which Filen hands out through a
//! command line tool, so the sign-in of Filen's own apps is done here to get one.

use std::time::Duration;

use argon2::{Algorithm, Argon2, Params, Version};
use pbkdf2::pbkdf2_hmac;
use serde::{de::DeserializeOwned, Deserialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha512};

use crate::error::{Error, Result};

const GATEWAY: &str = "https://gateway.filen.io";
const TIMEOUT: Duration = Duration::from_secs(30);
/// What Filen's apps send for an account without two-step sign-in.
const NO_CODE: &str = "XXXXXX";

#[derive(Deserialize)]
struct Answer {
    status: bool,
    #[serde(default)]
    message: String,
    #[serde(default)]
    code: String,
    #[serde(default)]
    data: Value,
}

/// Signs in and returns the key that stands for the account from then on.
pub async fn api_key(email: &str, password: &str, code: &str) -> Result<String> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Info {
        auth_version: u8,
        salt: String,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Session {
        api_key: String,
    }

    let info: Info = post("/v3/auth/info", json!({ "email": email })).await?;
    let version = info.auth_version;
    let password = password.to_owned();
    // Slow on purpose, so it is kept off the threads that answer the window.
    let proof = tokio::task::spawn_blocking(move || prove(version, &password, &info.salt))
        .await
        .map_err(|error| Error::Invalid(error.to_string()))??;
    let session: Session = post(
        "/v3/login",
        json!({
            "email": email,
            "password": proof,
            "twoFactorCode": if code.is_empty() { NO_CODE } else { code },
            "authVersion": version,
        }),
    )
    .await?;
    Ok(session.api_key)
}

async fn post<T: DeserializeOwned>(path: &str, body: Value) -> Result<T> {
    let failed = |error: reqwest::Error| {
        Error::Invalid(format!(
            "Filen could not be reached: {}",
            error.without_url()
        ))
    };
    let answer: Answer = reqwest::Client::builder()
        .timeout(TIMEOUT)
        .build()
        .map_err(failed)?
        .post(format!("{GATEWAY}{path}"))
        .json(&body)
        .send()
        .await
        .map_err(failed)?
        .json()
        .await
        .map_err(failed)?;
    if !answer.status {
        return Err(refusal(&answer));
    }
    serde_json::from_value(answer.data)
        .map_err(|_| Error::Invalid("Filen answered in a way Binbo does not know.".into()))
}

fn refusal(answer: &Answer) -> Error {
    Error::Invalid(match answer.code.as_str() {
        "email_or_password_wrong" => {
            "Filen did not accept the sign-in. Check the email and password.".into()
        }
        "enter_2fa" => "This account uses two-step sign-in. Enter its current code too.".into(),
        "wrong_2fa" => "Filen did not accept the two-step code. Try again with a new one.".into(),
        _ => format!("Filen did not accept the sign-in. {}", answer.message),
    })
}

/// What is sent in place of the password, which itself never leaves this PC. The other
/// half of the derived bytes is the key to the files, so that part is not sent.
fn prove(version: u8, password: &str, salt: &str) -> Result<String> {
    let mut derived = [0; 64];
    match version {
        2 => {
            pbkdf2_hmac::<Sha512>(password.as_bytes(), salt.as_bytes(), 200_000, &mut derived);
            let half = hex::encode(&derived[32..]);
            Ok(hex::encode(Sha512::digest(half)))
        }
        3 => {
            let unusable = || Error::Invalid("Filen sent a sign-in Binbo cannot use.".into());
            let salt = hex::decode(salt).map_err(|_| unusable())?;
            let params = Params::new(64 * 1024, 3, 4, Some(64)).map_err(|_| unusable())?;
            Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
                .hash_password_into(password.as_bytes(), &salt, &mut derived)
                .map_err(|_| unusable())?;
            Ok(hex::encode(&derived[32..]))
        }
        _ => Err(Error::Invalid(
            "Binbo cannot sign in to this kind of Filen account.".into(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The expected values were worked out separately with Node's crypto module.
    #[test]
    fn derives_what_filen_expects() {
        assert_eq!(
            prove(2, "correct horse", "a1b2c3").unwrap(),
            "9a3fec5cf0bd2ddc6d1a0da18998864e9be6004427330bfb935d3cbede3c2bc4\
             2764d921ee226f6a22a03c34f41bffb5f164a5aa623cff4417103012eedb8785"
        );
        assert_eq!(
            prove(3, "correct horse", "000102030405060708090a0b0c0d0e0f").unwrap(),
            "43819f1a166c5c395cc0310cbe702bc10416889ca1c90b2c9123a98ac18b602f"
        );
        assert!(prove(3, "correct horse", "not hex").is_err());
        assert!(prove(1, "correct horse", "").is_err());
    }
}
