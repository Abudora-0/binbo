//! The drives Binbo knows, and signing in to them.

use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    combined::Member,
    db::{Account, Db},
    drive::Root,
    error::{Error, Result},
    google::{self, Change, Credentials, TrashedFile},
    identity,
    koofr::Koofr,
    problem,
    provider::Provider,
    random,
    rclone::{
        client::{Client, Part},
        engine::Engine,
    },
    sign_in::{self, View},
};

const MAX_NAME_LENGTH: usize = 40;

/// What the services without a sign-in page for apps are given.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Login {
    /// For Backblaze the ID of an application key.
    pub email: String,
    /// For Koofr this is one made for Binbo, as it takes no other from an app. For
    /// Backblaze the application key itself.
    pub password: String,
    /// The Backblaze bucket the drive shows.
    #[serde(default)]
    pub bucket: String,
    /// The code of an account with two-step sign-in. Only good for half a minute.
    #[serde(default)]
    pub code: String,
}

/// How a service lets Binbo in.
pub enum Access {
    /// Through the browser, with the user's own Google app.
    Google(Credentials),
    /// With details typed in Binbo.
    Typed(Provider, Login),
}

impl Access {
    /// Gathers what `provider` needs, or says what is missing.
    pub fn new(db: &Db, provider: Provider, login: Option<Login>) -> Result<Self> {
        match provider {
            Provider::Google => Ok(Self::Google(google::credentials(db)?)),
            Provider::Backblaze => match login {
                Some(login)
                    if !login.email.trim().is_empty()
                        && !login.password.trim().is_empty()
                        && !login.bucket.trim().is_empty() =>
                {
                    Ok(Self::Typed(provider, login))
                }
                _ => Err(Error::Invalid(
                    "Enter the key ID, application key and bucket name.".into(),
                )),
            },
            Provider::Mega | Provider::Koofr => match login {
                Some(login) if !login.email.trim().is_empty() && !login.password.is_empty() => {
                    Ok(Self::Typed(provider, login))
                }
                _ => Err(Error::Invalid(format!(
                    "Enter your {} email and password.",
                    provider.name()
                ))),
            },
            Provider::Filen | Provider::Pcloud | Provider::Box => Err(Error::Invalid(format!(
                "Binbo no longer signs in to {}. The files there are untouched.",
                provider.name()
            ))),
            Provider::Combined => Err(Error::Invalid(
                "A combined drive has no sign-in of its own.".into(),
            )),
        }
    }

    fn provider(&self) -> Provider {
        match self {
            Self::Google(_) => Provider::Google,
            Self::Typed(provider, _) => *provider,
        }
    }

    /// Signs in where that takes a browser, and returns what rclone has to keep.
    async fn parameters(&self, engine: &Engine, view: &View<'_>) -> Result<Value> {
        let (provider, login) = match self {
            Self::Google(client) => {
                return Ok(json!({
                    "token": sign_in::authorize(engine, client, view).await?,
                    // The token is fresh, so rclone must not start a sign-in of its own.
                    "config_refresh_token": "false",
                    "client_id": client.id,
                    "client_secret": client.secret,
                    "scope": "drive",
                }));
            }
            Self::Typed(provider, login) => (*provider, login),
        };
        let (email, code) = (login.email.trim(), login.code.trim());
        Ok(match provider {
            Provider::Koofr => json!({
                "provider": "koofr",
                "user": email,
                "password": login.password.trim(),
            }),
            Provider::Backblaze => json!({
                "account": email,
                "key": login.password.trim(),
                "bucket": login.bucket.trim(),
            }),
            _ => json!({
                "user": email,
                "pass": login.password,
                "2fa": code,
                // From an earlier sign-in, which rclone would try to carry on.
                "session_id": "",
                "master_key": "",
            }),
        })
    }
}

/// Signs in and records the account once the service answers. Nothing is left in the
/// rclone config if any step fails.
pub async fn connect(
    db: &Db,
    engine: &Engine,
    access: Access,
    display_name: &str,
    view: &View<'_>,
) -> Result<Account> {
    let name = validate_name(db, display_name, None)?;
    let provider = access.provider();
    let remote = new_remote(provider)?;
    let parameters = access.parameters(engine, view).await?;
    let client = engine.client()?;

    let signed_in = async {
        create(&client, provider, &remote, &parameters).await?;
        // Prove the sign-in works before keeping the account.
        prove(&client, provider, &remote).await
    };
    let result = match signed_in.await {
        Ok(()) => db.insert_account(name, &remote, provider),
        Err(error) => Err(error),
    };
    match result {
        // The address is only a label, so the account is kept without it.
        Ok(account) => Ok(identify(db, &client, account.id)
            .await
            .unwrap_or_else(|error| {
                log::warn!("{error}");
                account
            })),
        Err(error) => {
            discard(&client, provider, &remote).await;
            Err(error)
        }
    }
}

/// The remote that holds a Backblaze key. The account's own remote is an alias into
/// one bucket of it, so paths start inside the bucket.
fn key_remote(remote: &str) -> String {
    format!("{remote}_key")
}

/// Every rclone remote an account keeps, the one it points at first.
pub(crate) fn remote_names(provider: Provider, remote: &str) -> Vec<String> {
    remotes(provider, remote, &Value::Null)
        .into_iter()
        .map(|(name, _, _)| name)
        .collect()
}

/// The rclone remotes one account needs: name, type and settings.
fn remotes(
    provider: Provider,
    remote: &str,
    parameters: &Value,
) -> Vec<(String, &'static str, Value)> {
    if provider != Provider::Backblaze {
        return vec![(remote.to_owned(), provider.backend(), parameters.clone())];
    }
    let base = key_remote(remote);
    let bucket = parameters["bucket"].as_str().unwrap_or_default();
    let alias = json!({ "remote": format!("{base}:{bucket}") });
    // Removed and replaced files are hidden, which keeps them to be brought back.
    let key = json!({
        "account": parameters["account"],
        "key": parameters["key"],
        "hard_delete": "false",
    });
    vec![
        (base, provider.backend(), key),
        (remote.to_owned(), "alias", alias),
    ]
}

async fn create(
    client: &Client,
    provider: Provider,
    remote: &str,
    parameters: &Value,
) -> Result<()> {
    for (name, kind, parameters) in remotes(provider, remote, parameters) {
        let params = json!({
            "name": name,
            "type": kind,
            "parameters": parameters,
            "opt": { "obscure": true },
        });
        client.call::<Value>("config/create", params).await?;
    }
    Ok(())
}

/// Removes remotes nothing will use, so a failure is only worth noting.
async fn discard(client: &Client, provider: Provider, remote: &str) {
    for (name, _, _) in remotes(provider, remote, &Value::Null) {
        if let Err(error) = client.delete_remote(&name).await {
            log::warn!("could not remove unused remote {name}: {error}");
        }
    }
}

fn new_remote(provider: Provider) -> Result<String> {
    Ok(format!("{}_{}", provider.prefix(), random::hex::<4>()?))
}

/// Asks the service which account a drive is signed in to, and remembers the answer.
pub async fn identify(db: &Db, client: &Client, id: i64) -> Result<Account> {
    let account = find(db, id)?;
    let remote = &account.rclone_remote_name;
    let email = match account.provider {
        // There is nobody to ask.
        Provider::Combined | Provider::Pcloud | Provider::Box => return Ok(account),
        // A key has no address, so the drive is labelled with its bucket.
        Provider::Backblaze => {
            let target = typed_email(client, remote, "remote").await?;
            target
                .split_once(':')
                .map_or_else(String::new, |(_, bucket)| bucket.to_owned())
        }
        Provider::Mega | Provider::Koofr => typed_email(client, remote, "user").await?,
        Provider::Filen => typed_email(client, remote, "email").await?,
        Provider::Google => {
            // Has rclone renew the token first, if it has run out.
            prove(client, account.provider, remote).await?;
            identity::email(&token(client, remote).await?).await?
        }
    };
    db.set_account_email(id, Some(&email))?;
    find(db, id)
}

async fn typed_email(client: &Client, remote: &str, option: &str) -> Result<String> {
    let config = config(client, remote).await?;
    Ok(config[option].as_str().unwrap_or_default().to_owned())
}

/// Shows several drives as one. The drives themselves stay as they are.
pub fn combine(db: &Db, display_name: &str, members: &[i64]) -> Result<Account> {
    let name = validate_name(db, display_name, None)?;
    expect_members(db, None, members)?;
    db.insert_combined(name, &new_remote(Provider::Combined)?, members)
}

/// Whether `members` can be shown as one drive, `id` being the one they would form.
pub fn expect_members(db: &Db, id: Option<i64>, members: &[i64]) -> Result<()> {
    if members.len() < 2 {
        return Err(Error::Invalid("Choose at least two drives.".into()));
    }
    for (index, member) in members.iter().enumerate() {
        let account = find(db, *member)?;
        if account.provider == Provider::Backblaze {
            return Err(Error::Invalid(format!(
                "{} cannot be combined: Backblaze does not report free space, so it would \
                 get every new file.",
                account.display_name
            )));
        }
        if account.provider == Provider::Combined || members[..index].contains(member) {
            return Err(Error::Invalid(format!(
                "{} cannot be added here.",
                account.display_name
            )));
        }
        let taken = db
            .combined_with(*member)?
            .filter(|other| Some(*other) != id);
        if let Some(other) = taken {
            return Err(Error::Invalid(format!(
                "{} is already part of {}.",
                account.display_name,
                find(db, other)?.display_name
            )));
        }
    }
    Ok(())
}

/// The accounts that hold a drive's files: itself, or the ones it combines.
pub fn holders(db: &Db, account: &Account) -> Result<Vec<Account>> {
    if account.provider == Provider::Combined {
        account.members.iter().map(|id| find(db, *id)).collect()
    } else {
        Ok(vec![account.clone()])
    }
}

/// The rclone filesystems of a drive.
pub fn root(db: &Db, id: i64) -> Result<Root> {
    let holders = holders(db, &find(db, id)?)?;
    Ok(Root::combined(holders.iter().map(|holder| {
        Root::cloud(holder.provider, &holder.rclone_remote_name)
    })))
}

/// The drives that hold an account's files, ready to be listed.
pub fn members(db: &Db, id: i64) -> Result<Vec<Member>> {
    Ok(holders(db, &find(db, id)?)?
        .into_iter()
        .map(|holder| Member {
            root: Root::cloud(holder.provider, &holder.rclone_remote_name),
            id: holder.id,
            name: holder.display_name,
        })
        .collect())
}

/// Whether two accounts reach any of the same files.
pub fn share_files(a: &Account, b: &Account) -> bool {
    a.id == b.id || a.members.contains(&b.id) || b.members.contains(&a.id)
}

/// Part of a file picked by its Drive id. rclone only knows paths, which cannot
/// tell apart two files with one name.
pub async fn read_file(
    db: &Db,
    client: &Client,
    id: i64,
    file: &str,
    start: u64,
    limit: u64,
) -> Result<Part> {
    let remote = google_remote(db, id)?;
    let first = google::read_file(&token(client, &remote).await?, file, start, limit).await?;
    if let Some(part) = first {
        return Ok(part);
    }
    // The token has run out. Asking Drive anything makes rclone renew it.
    prove(client, Provider::Google, &remote).await?;
    google::read_file(&token(client, &remote).await?, file, start, limit)
        .await?
        .ok_or_else(signed_out)
}

/// Changes an item picked by its Drive id, for a name rclone's paths cannot tell apart.
pub async fn change_file(
    db: &Db,
    client: &Client,
    id: i64,
    file: &str,
    change: &Change,
) -> Result<()> {
    change_google_file(client, &google_remote(db, id)?, file, change).await
}

pub async fn change_google_file(
    client: &Client,
    remote: &str,
    file: &str,
    change: &Change,
) -> Result<()> {
    if google::change_file(&token(client, remote).await?, file, change)
        .await?
        .is_none()
    {
        prove(client, Provider::Google, remote).await?;
        google::change_file(&token(client, remote).await?, file, change)
            .await?
            .ok_or_else(signed_out)?;
    }
    // rclone remembers which id each path led to, and that just changed behind its back.
    forget_connections(client).await
}

/// What is in the trash of a Google drive, and whether there is more than Binbo reads.
pub async fn google_trash(client: &Client, remote: &str) -> Result<(Vec<TrashedFile>, bool)> {
    if let Some(trash) = google::trash(&token(client, remote).await?).await? {
        return Ok(trash);
    }
    prove(client, Provider::Google, remote).await?;
    google::trash(&token(client, remote).await?)
        .await?
        .ok_or_else(signed_out)
}

pub async fn koofr(client: &Client, remote: &str) -> Result<Koofr> {
    Koofr::from_config(&config(client, remote).await?)
}

fn signed_out() -> Error {
    Error::Invalid(format!(
        "Google no longer accepts this sign-in. {}",
        problem::RECONNECT
    ))
}

/// Only Google Drive is reached by file id.
fn google_remote(db: &Db, id: i64) -> Result<String> {
    let account = find(db, id)?;
    if account.provider != Provider::Google {
        return Err(Error::Invalid(
            "Several items here share that name. Rename one on the service's own website first."
                .into(),
        ));
    }
    Ok(account.rclone_remote_name)
}

pub(crate) async fn config(client: &Client, remote: &str) -> Result<Value> {
    client.call("config/get", json!({ "name": remote })).await
}

async fn token(client: &Client, remote: &str) -> Result<String> {
    expect_token(&config(client, remote).await?)
}

fn expect_token(config: &Value) -> Result<String> {
    access_token(config).ok_or_else(|| Error::Invalid("This drive has no sign-in yet.".into()))
}

/// rclone keeps the token as JSON inside the remote's settings.
fn access_token(config: &Value) -> Option<String> {
    let token: Value = serde_json::from_str(config["token"].as_str()?).ok()?;
    token["access_token"].as_str().map(str::to_owned)
}

/// Signs an existing account in again, so its pairs and history stay. Nothing is
/// changed unless the service hands over a new token.
pub async fn reconnect(
    db: &Db,
    engine: &Engine,
    access: Access,
    id: i64,
    view: &View<'_>,
) -> Result<()> {
    let remote = find(db, id)?.rclone_remote_name;
    let mut parameters = access.parameters(engine, view).await?;
    let client = engine.client()?;
    let provider_of_typed = match access {
        Access::Typed(provider, _) => {
            parameters = tried(&client, provider, parameters).await?;
            Some(provider)
        }
        Access::Google(_) => None,
    };

    let updates = match provider_of_typed {
        Some(Provider::Backblaze) => remotes(Provider::Backblaze, &remote, &parameters)
            .into_iter()
            .map(|(name, _, parameters)| (name, parameters))
            .collect(),
        _ => vec![(remote.clone(), parameters)],
    };
    for (name, parameters) in updates {
        let params = json!({
            "name": name,
            "parameters": parameters,
            // Passwords were obscured when they were tried.
            "opt": { "noObscure": true },
        });
        client.call::<Value>("config/update", params).await?;
    }
    // rclone keeps the connections it has opened, with the token they started with.
    forget_connections(&client).await
}

/// Signs in on the side, so a mistyped password cannot replace one that works. What
/// that leaves is handed on, as MEGA takes a two-step code for one sign-in only.
async fn tried(client: &Client, provider: Provider, parameters: Value) -> Result<Value> {
    let trial = new_remote(provider)?;
    let signed_in = async {
        create(client, provider, &trial, &parameters).await?;
        prove(client, provider, &trial).await?;
        config(client, &trial).await
    }
    .await;
    discard(client, provider, &trial).await;
    let mut session = signed_in?;
    // A Backblaze key needs no session, and nothing in it is stored obscured.
    if provider == Provider::Backblaze {
        return Ok(parameters);
    }
    if let Some(settings) = session.as_object_mut() {
        settings.remove("type");
        if provider == Provider::Mega {
            settings.insert("2fa".into(), "".into());
        }
    }
    Ok(session)
}

pub(crate) async fn forget_connections(client: &Client) -> Result<()> {
    client.call::<Value>("fscache/clear", json!({})).await?;
    Ok(())
}

/// Checks that the service answers after a sign-in.
pub async fn check(db: &Db, client: &Client, id: i64) -> Result<()> {
    let account = find(db, id)?;
    prove(client, account.provider, &account.rclone_remote_name).await
}

async fn prove(client: &Client, provider: Provider, remote: &str) -> Result<()> {
    // Backblaze cannot report its space, so the bucket is listed instead.
    if provider == Provider::Backblaze {
        client.list(&format!("{remote}:"), "").await?;
        return Ok(());
    }
    client
        .call::<Value>("operations/about", json!({ "fs": format!("{remote}:") }))
        .await?;
    Ok(())
}

pub fn find(db: &Db, id: i64) -> Result<Account> {
    db.account(id)?
        .ok_or_else(|| Error::Invalid("That drive is no longer in Binbo.".into()))
}

pub fn rename(db: &Db, id: i64, display_name: &str) -> Result<()> {
    find(db, id)?;
    let name = validate_name(db, display_name, Some(id))?;
    db.rename_account(id, name)
}

/// Refuses a drive that a combined drive still needs.
pub fn expect_alone(db: &Db, id: i64) -> Result<()> {
    match db.combined_with(id)? {
        None => Ok(()),
        Some(combined) => Err(Error::Invalid(format!(
            "{} is part of {}. Take it out of there first.",
            find(db, id)?.display_name,
            find(db, combined)?.display_name
        ))),
    }
}

/// Forgets the account on this PC. Nothing in the drive is touched.
pub async fn remove(db: &Db, client: &Client, id: i64) -> Result<()> {
    let account = find(db, id)?;
    expect_alone(db, id)?;
    // A combined drive has nothing in the rclone config.
    if account.provider != Provider::Combined {
        // The token goes first: if that fails, the account stays visible and can be retried.
        client.delete_remote(&account.rclone_remote_name).await?;
        if account.provider == Provider::Backblaze {
            client
                .delete_remote(&key_remote(&account.rclone_remote_name))
                .await?;
        }
    }
    db.delete_account(id)
}

fn validate_name<'a>(db: &Db, name: &'a str, renaming: Option<i64>) -> Result<&'a str> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Error::Invalid("Give the drive a name.".into()));
    }
    if name.chars().count() > MAX_NAME_LENGTH {
        return Err(Error::Invalid(format!(
            "Keep the name under {MAX_NAME_LENGTH} characters."
        )));
    }
    if db.account_name_taken(name, renaming)? {
        return Err(Error::Invalid(format!(
            "You already have a drive called {name}."
        )));
    }
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_token_rclone_keeps() {
        let config =
            json!({ "token": r#"{"access_token":"abc","expiry":"2026-01-01T00:00:00Z"}"# });
        assert_eq!(access_token(&config).as_deref(), Some("abc"));
        assert_eq!(access_token(&json!({ "type": "drive" })), None);
    }

    #[test]
    fn combines_only_drives_that_are_free() {
        let folder = tempfile::tempdir().unwrap();
        let db = Db::open(&folder.path().join("binbo.db")).unwrap();
        let add = |name: &str, provider| {
            db.insert_account(name, &format!("r_{name}"), provider)
                .unwrap()
                .id
        };
        let google = add("Google", Provider::Google);
        let mega = add("Mega", Provider::Mega);
        let koofr = add("Koofr", Provider::Koofr);

        assert!(combine(&db, "All", &[google]).is_err());
        assert!(combine(&db, "All", &[google, google]).is_err());
        assert!(combine(&db, "Mega", &[google, mega]).is_err());
        let all = combine(&db, "All", &[google, mega]).unwrap();
        assert!(combine(&db, "More", &[mega, koofr]).is_err());
        assert!(combine(&db, "More", &[all.id, koofr]).is_err());
        // Its own members do not stand in the way of changing it.
        assert!(expect_members(&db, Some(all.id), &[google, mega, koofr]).is_ok());

        let root = root(&db, all.id).unwrap();
        assert!(root.is_combined() && root.fs().contains("r_Google:"));
        assert_eq!(super::root(&db, mega).unwrap().fs(), "r_Mega:");
        let account = |id| find(&db, id).unwrap();
        assert!(share_files(&account(mega), &all) && share_files(&all, &account(mega)));
        assert!(!share_files(&account(koofr), &all));
    }
}
