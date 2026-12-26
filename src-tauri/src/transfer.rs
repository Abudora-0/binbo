//! Moving drives from the PC to the phone. What goes across is encrypted with a key made
//! from a short code, and cut into pieces small enough to show as QR codes.

use std::{
    collections::BTreeMap,
    io::{Read, Write},
};

use argon2::{Algorithm, Argon2, Params, Version};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use chacha20poly1305::{
    aead::{Aead, KeyInit},
    XChaCha20Poly1305,
};
use flate2::{read::DeflateDecoder, write::DeflateEncoder, Compression};
use qrcodegen::{QrCode, QrCodeEcc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::{
    accounts,
    db::{Account, Db},
    error::{Error, Result},
    provider::Provider,
    random,
    rclone::client::Client,
};

const PREFIX: &str = "BINBO1";
/// Characters of data in one QR code, which keeps each easy to scan off a screen.
const PART_SIZE: usize = 800;
const MAX_PARTS: usize = 32;
const CODE_LENGTH: usize = 8;
/// No I, L, O or U, which are easy to misread.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const SALT_SIZE: usize = 16;
const NONCE_SIZE: usize = 24;
const MAX_UNPACKED: u64 = 1024 * 1024;

/// The drives being handed to the phone.
#[derive(Debug, Serialize, Deserialize)]
pub struct Bundle {
    pub drives: Vec<Drive>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Drive {
    pub name: String,
    pub remote: String,
    pub provider: Provider,
    pub color: i64,
    pub email: Option<String>,
    /// rclone's settings by remote name. A combined drive has none.
    #[serde(default)]
    pub remotes: BTreeMap<String, Map<String, Value>>,
    /// The remote names of the drives a combined drive is made of.
    #[serde(default)]
    pub members: Vec<String>,
}

/// What the PC shows.
#[derive(Serialize)]
pub struct Setup {
    pub code: String,
    pub codes: Vec<Qr>,
}

/// A QR code as the outline of its dark squares, `size` squares a side.
#[derive(Serialize)]
pub struct Qr {
    pub size: i32,
    pub path: String,
}

/// One scanned QR code of a transfer.
#[derive(Debug, Serialize)]
pub struct Part {
    pub id: String,
    pub index: usize,
    pub count: usize,
    pub text: String,
}

/// Gathers the chosen drives, and each combined drive whose members are all among them.
pub async fn export(db: &Db, client: &Client, chosen: &[i64]) -> Result<Bundle> {
    let accounts = db.accounts()?;
    let remote_of = |id: &i64| {
        accounts
            .iter()
            .find(|account| account.id == *id && chosen.contains(id))
            .map(|account| account.rclone_remote_name.clone())
    };

    let mut drives = Vec::new();
    for account in &accounts {
        let mut drive = Drive {
            name: account.display_name.clone(),
            remote: account.rclone_remote_name.clone(),
            provider: account.provider,
            color: account.color_slot,
            email: account.email.clone(),
            remotes: BTreeMap::new(),
            members: Vec::new(),
        };
        if account.provider == Provider::Combined {
            match account.members.iter().map(remote_of).collect() {
                Some(members) => drive.members = members,
                None => continue,
            }
        } else if chosen.contains(&account.id) {
            for name in accounts::remote_names(account.provider, &account.rclone_remote_name) {
                let settings = accounts::config(client, &name).await?;
                drive.remotes.insert(name, slim(account, settings)?);
            }
        } else {
            continue;
        }
        drives.push(drive);
    }
    if drives.is_empty() {
        return Err(Error::Invalid("Choose at least one drive.".into()));
    }
    Ok(Bundle { drives })
}

/// Leaves out what the phone can do without, so there is less to scan.
fn slim(account: &Account, settings: Value) -> Result<Map<String, Value>> {
    let Value::Object(mut settings) = settings else {
        return Err(missing(&account.display_name));
    };
    if !settings.contains_key("type") {
        return Err(missing(&account.display_name));
    }
    settings.retain(|_, value| value != "");
    if account.provider == Provider::Google {
        if let Some(token) = settings.get_mut("token") {
            if let Some(expired) = token.as_str().and_then(without_access_token) {
                *token = expired.into();
            }
        }
    }
    Ok(settings)
}

fn missing(name: &str) -> Error {
    Error::Invalid(format!(
        "{name} has no sign-in to send. Reconnect it first."
    ))
}

/// The same token, marked as run out. The phone gets its own from the refresh token.
fn without_access_token(token: &str) -> Option<String> {
    let mut token: Value = serde_json::from_str(token).ok()?;
    token["refresh_token"]
        .as_str()
        .filter(|it| !it.is_empty())?;
    // rclone takes an empty access token for no token at all.
    token["access_token"] = "expired".into();
    token["expiry"] = "2000-01-01T00:00:00Z".into();
    Some(token.to_string())
}

/// The QR codes to show, and the code that opens them. Slow on purpose.
pub fn setup(bundle: &Bundle) -> Result<Setup> {
    let (code, parts) = seal(bundle)?;
    Ok(Setup {
        code,
        codes: parts.iter().map(|part| qr(part)).collect::<Result<_>>()?,
    })
}

/// Encrypts the bundle under a new code and cuts it into pieces.
pub fn seal(bundle: &Bundle) -> Result<(String, Vec<String>)> {
    let code: String = random::bytes::<CODE_LENGTH>()?
        .iter()
        .map(|byte| ALPHABET[usize::from(byte % 32)] as char)
        .collect();
    let salt = random::bytes::<SALT_SIZE>()?;
    let nonce = random::bytes::<NONCE_SIZE>()?;

    let mut packer = DeflateEncoder::new(Vec::new(), Compression::best());
    packer.write_all(&serde_json::to_vec(bundle).map_err(unreadable)?)?;
    let sealed = cipher(&code, &salt)?
        .encrypt(&nonce.into(), packer.finish()?.as_slice())
        .map_err(|_| Error::Secret("could not encrypt the drives".into()))?;

    let text = URL_SAFE_NO_PAD.encode([salt.as_slice(), &nonce, &sealed].concat());
    let id = random::hex::<3>()?;
    let count = text.len().div_ceil(PART_SIZE);
    if count > MAX_PARTS {
        return Err(Error::Invalid("Choose fewer drives at a time.".into()));
    }
    let parts = text
        .as_bytes()
        .chunks(PART_SIZE)
        .enumerate()
        .map(|(index, chunk)| {
            let chunk = String::from_utf8_lossy(chunk);
            format!("{PREFIX}:{id}:{}/{count}:{chunk}", index + 1)
        })
        .collect();
    Ok((code, parts))
}

/// Reads what a QR code held. `text` is kept whole, to be opened later.
pub fn part(text: &str) -> Result<Part> {
    let unknown = || Error::Invalid("That is not a Binbo code.".into());
    let mut fields = text.splitn(4, ':');
    let (Some(PREFIX), Some(id), Some(place), Some(_)) =
        (fields.next(), fields.next(), fields.next(), fields.next())
    else {
        return Err(unknown());
    };
    let (index, count) = place.split_once('/').ok_or_else(unknown)?;
    let index: usize = index.parse().map_err(|_| unknown())?;
    let count: usize = count.parse().map_err(|_| unknown())?;
    if count > MAX_PARTS || !(1..=count).contains(&index) {
        return Err(unknown());
    }
    Ok(Part {
        id: id.to_owned(),
        index,
        count,
        text: text.to_owned(),
    })
}

/// Decrypts the scanned pieces, given in any order. Slow on purpose.
pub fn open(parts: &[String], code: &str) -> Result<Bundle> {
    let mut parts = parts
        .iter()
        .map(|text| part(text))
        .collect::<Result<Vec<_>>>()?;
    parts.sort_by_key(|part| part.index);
    let whole = parts.first().is_some_and(|first| {
        parts.len() == first.count
            && parts.iter().enumerate().all(|(position, part)| {
                part.index == position + 1 && part.id == first.id && part.count == first.count
            })
    });
    if !whole {
        return Err(Error::Invalid(
            "Some codes are missing. Scan them again.".into(),
        ));
    }

    let text: String = parts
        .iter()
        .filter_map(|part| part.text.splitn(4, ':').nth(3))
        .collect();
    let damaged = || Error::Invalid("Those codes are damaged. Scan them again.".into());
    let bytes = URL_SAFE_NO_PAD.decode(text).map_err(|_| damaged())?;
    let (salt, rest) = bytes.split_first_chunk::<SALT_SIZE>().ok_or_else(damaged)?;
    let (nonce, sealed) = rest.split_first_chunk::<NONCE_SIZE>().ok_or_else(damaged)?;
    let packed = cipher(&typed(code), salt)?
        .decrypt(&(*nonce).into(), sealed)
        .map_err(|_| Error::Invalid("That code does not match.".into()))?;

    let mut unpacked = Vec::new();
    DeflateDecoder::new(packed.as_slice())
        .take(MAX_UNPACKED)
        .read_to_end(&mut unpacked)?;
    serde_json::from_slice(&unpacked).map_err(unreadable)
}

/// The code as typed: any case, with or without the dash.
fn typed(code: &str) -> String {
    code.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|letter| match letter.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            other => other,
        })
        .collect()
}

fn cipher(code: &str, salt: &[u8]) -> Result<XChaCha20Poly1305> {
    let failed = |error: argon2::Error| Error::Secret(error.to_string());
    // Guessing has to pay this for every try.
    let params = Params::new(64 * 1024, 3, 1, Some(32)).map_err(failed)?;
    let mut key = [0u8; 32];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(code.as_bytes(), salt, &mut key)
        .map_err(failed)?;
    Ok(XChaCha20Poly1305::new(&key.into()))
}

fn unreadable(_: serde_json::Error) -> Error {
    // The parser's own words could quote a secret.
    Error::Invalid("Binbo could not read what was scanned.".into())
}

fn qr(text: &str) -> Result<Qr> {
    let code = QrCode::encode_text(text, QrCodeEcc::Medium)
        .map_err(|_| Error::Invalid("That is too much for a QR code.".into()))?;
    let size = code.size();
    let path = (0..size)
        .flat_map(|y| (0..size).map(move |x| (x, y)))
        .filter(|&(x, y)| code.get_module(x, y))
        .map(|(x, y)| format!("M{x} {y}h1v1h-1z"))
        .collect();
    Ok(Qr { size, path })
}

/// Adds the drives to this device. One that is already here is brought up to date, and one
/// with the same name under another sign-in is replaced.
pub async fn import(db: &Db, client: &Client, bundle: Bundle) -> Result<usize> {
    check(&bundle)?;
    let (combined, plain): (Vec<_>, Vec<_>) = bundle
        .drives
        .into_iter()
        .partition(|drive| drive.provider == Provider::Combined);

    for drive in &plain {
        for account in db.accounts()? {
            if same_name(&account, drive) && account.rclone_remote_name != drive.remote {
                forget(db, client, &account).await?;
            }
        }
        for (name, settings) in &drive.remotes {
            create(client, name, settings).await?;
        }
        let account = match find(db, &drive.remote)? {
            Some(account) => account,
            None => db.insert_account(&drive.remote, &drive.remote, drive.provider)?,
        };
        db.set_details(account.id, &drive.name, drive.color, drive.email.as_deref())?;
    }
    for drive in &combined {
        let members = drive
            .members
            .iter()
            .filter_map(|remote| find(db, remote).transpose())
            .map(|account| account.map(|account| account.id))
            .collect::<Result<Vec<_>>>()?;
        // A combined drive is only a list of others, so it is simply made again.
        for account in db.accounts()? {
            let replaced = account.rclone_remote_name == drive.remote
                || same_name(&account, drive)
                || account.members.iter().any(|id| members.contains(id));
            if replaced {
                forget(db, client, &account).await?;
            }
        }
        let account = db.insert_combined(&drive.name, &drive.remote, &members)?;
        db.set_details(account.id, &drive.name, drive.color, drive.email.as_deref())?;
    }
    for account in db.accounts()? {
        if account.provider == Provider::Combined && account.members.len() < 2 {
            db.delete_account(account.id)?;
        }
    }
    // rclone keeps the connections it has opened, with the token they started with.
    accounts::forget_connections(client).await?;
    Ok(plain.len() + combined.len())
}

/// Refuses anything Binbo itself would not have sent. A code from someone else must not
/// be able to point rclone at this device's own files.
fn check(bundle: &Bundle) -> Result<()> {
    let refused = || Error::Invalid("Those codes did not come from Binbo.".into());
    let plain: Vec<&str> = bundle
        .drives
        .iter()
        .filter(|drive| drive.provider != Provider::Combined)
        .map(|drive| drive.remote.as_str())
        .collect();
    for drive in &bundle.drives {
        let named = drive
            .remote
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || letter == '_');
        if !named || drive.remote.is_empty() || drive.name.trim().is_empty() {
            return Err(refused());
        }
        if drive.provider == Provider::Combined {
            let known = drive
                .members
                .iter()
                .all(|member| plain.contains(&member.as_str()));
            if !known || !drive.remotes.is_empty() {
                return Err(refused());
            }
            continue;
        }
        let expected = accounts::remote_names(drive.provider, &drive.remote);
        if drive.remotes.len() != expected.len() {
            return Err(refused());
        }
        for name in &expected {
            let settings = drive.remotes.get(name).ok_or_else(refused)?;
            let kind = settings.get("type").and_then(Value::as_str);
            // Backblaze is an alias into one bucket of the remote that holds its key.
            let sound = if drive.provider != Provider::Backblaze {
                kind == Some(drive.provider.backend())
            } else if *name == drive.remote {
                let target = settings.get("remote").and_then(Value::as_str);
                let base = format!("{}:", expected[0]);
                kind == Some("alias") && target.is_some_and(|it| it.starts_with(&base))
            } else {
                kind == Some(drive.provider.backend())
            };
            if !sound {
                return Err(refused());
            }
        }
    }
    Ok(())
}

async fn create(client: &Client, name: &str, settings: &Map<String, Value>) -> Result<()> {
    let mut parameters = settings.clone();
    let kind = parameters.remove("type").unwrap_or_default();
    if kind == "drive" {
        // The token is there already, so rclone must not start a sign-in of its own.
        parameters.insert("config_refresh_token".into(), "false".into());
    }
    let params = json!({
        "name": name,
        "type": kind,
        "parameters": parameters,
        // Passwords arrive obscured, as rclone keeps them.
        "opt": { "noObscure": true },
    });
    client.call::<Value>("config/create", params).await?;
    Ok(())
}

async fn forget(db: &Db, client: &Client, account: &Account) -> Result<()> {
    if account.provider != Provider::Combined {
        for name in accounts::remote_names(account.provider, &account.rclone_remote_name) {
            client.delete_remote(&name).await?;
        }
    }
    db.delete_account(account.id)
}

fn find(db: &Db, remote: &str) -> Result<Option<Account>> {
    Ok(db
        .accounts()?
        .into_iter()
        .find(|account| account.rclone_remote_name == remote))
}

fn same_name(account: &Account, drive: &Drive) -> bool {
    account.display_name.eq_ignore_ascii_case(&drive.name)
}
