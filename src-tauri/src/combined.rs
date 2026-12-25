//! Browsing several drives as one, and changing what is in them.
//!
//! rclone can merge drives by itself, but it stays silent about one that does not
//! answer and does not say where a file is kept. So each drive is asked here, and
//! folders with the same name are shown as one. A drive on its own is a list of one.

use std::{
    collections::{HashMap, HashSet},
    future::Future,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use serde::Serialize;
use tokio::sync::Mutex;

use crate::{
    drive::{self, IdChange, Item, Root, Transfer},
    error::{Error, Result},
    platform, problem,
    rclone::client::{Client, Entry},
};

/// One of the drives being shown together.
#[derive(Debug, Clone)]
pub struct Member {
    pub id: i64,
    pub name: String,
    pub root: Root,
}

#[derive(Debug, Serialize)]
pub struct Row {
    #[serde(flatten)]
    pub entry: Entry,
    /// The drives that hold it. Only a folder can be on several.
    pub drives: Vec<i64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Missing {
    pub account_id: i64,
    pub reason: String,
}

#[derive(Debug, Serialize)]
pub struct Listing {
    pub entries: Vec<Row>,
    /// Drives that did not answer, whose files are therefore not shown.
    pub missing: Vec<Missing>,
}

/// What one drive has in a folder, or `None` if it does not have the folder.
type Seen = Option<Vec<Entry>>;

/// Asks every member at the same time and returns the answers in the same order.
async fn ask<T, F>(members: &[Member], question: impl Fn(Member) -> F) -> Vec<Result<T>>
where
    T: Send + 'static,
    F: Future<Output = Result<T>> + Send + 'static,
{
    let asked: Vec<_> = members
        .iter()
        .map(|member| tokio::spawn(question(member.clone())))
        .collect();
    let mut answers = Vec::with_capacity(asked.len());
    for answer in asked {
        answers.push(
            answer
                .await
                .unwrap_or_else(|error| Err(Error::Rclone(error.to_string()))),
        );
    }
    answers
}

async fn look(client: &Client, members: &[Member], path: &str) -> Vec<Result<Seen>> {
    ask(members, |member| {
        let (client, path) = (client.clone(), path.to_owned());
        async move {
            match drive::list(&client, &member.root, &path).await {
                Ok(entries) => Ok(Some(entries)),
                Err(error) if problem::is_missing_folder(&error) => Ok(None),
                Err(error) => Err(error),
            }
        }
    })
    .await
}

/// Like `look`, but only satisfied when every member has answered. Without that, a
/// change could miss part of a folder.
async fn look_closely(client: &Client, members: &[Member], path: &str) -> Result<Vec<Seen>> {
    let answers = look(client, members, path).await;
    members
        .iter()
        .zip(answers)
        .map(|(member, answer)| {
            answer.map_err(|error| {
                Error::Invalid(format!(
                    "Nothing was changed, because {} did not answer. {}",
                    member.name,
                    error.user_message()
                ))
            })
        })
        .collect()
}

fn missing_folder() -> Error {
    Error::Invalid("That folder is no longer there. Refresh and try again.".into())
}

pub async fn list(client: &Client, members: &[Member], path: &str) -> Result<Listing> {
    gather(members, look(client, members, path).await)
}

/// Everything in every member, so that a search can look through it.
pub async fn everything(client: &Client, members: &[Member]) -> Result<Listing> {
    let answers = ask(members, |member| {
        let client = client.clone();
        async move { drive::everything(&client, &member.root).await.map(Some) }
    })
    .await;
    gather(members, answers)
}

fn gather(members: &[Member], answers: Vec<Result<Seen>>) -> Result<Listing> {
    let mut found = Vec::new();
    let mut missing = Vec::new();
    let mut failure = None;
    for (member, answer) in members.iter().zip(answers) {
        match answer {
            Ok(Some(entries)) => found.push((member.id, entries)),
            Ok(None) => {}
            Err(error) => {
                missing.push(Missing {
                    account_id: member.id,
                    reason: error.user_message(),
                });
                failure = Some(error);
            }
        }
    }
    if found.is_empty() {
        return Err(failure.unwrap_or_else(missing_folder));
    }
    Ok(Listing {
        entries: merge(found),
        missing,
    })
}

fn merge(found: Vec<(i64, Vec<Entry>)>) -> Vec<Row> {
    let mut repeated = HashSet::new();
    for (_, entries) in &found {
        let mut names = HashSet::new();
        for entry in entries.iter().filter(|entry| entry.is_dir) {
            if !names.insert(&entry.path) {
                repeated.insert(entry.path.clone());
            }
        }
    }

    let mut rows: Vec<Row> = Vec::new();
    let mut folders: HashMap<String, usize> = HashMap::new();
    for (drive, entries) in found {
        for entry in entries {
            if entry.is_dir && !repeated.contains(&entry.path) {
                if let Some(at) = folders.get(&entry.path) {
                    let row = &mut rows[*at];
                    row.drives.push(drive);
                    // Each drive has its own id for the folder, so none stands for all.
                    row.entry.id = None;
                    if entry.mod_time > row.entry.mod_time {
                        row.entry.mod_time = entry.mod_time;
                    }
                    continue;
                }
                folders.insert(entry.path.clone(), rows.len());
            }
            rows.push(Row {
                entry,
                drives: vec![drive],
            });
        }
    }
    rows
}

/// The members that hold an item, as long as that is still what the user was shown.
fn holders<'a>(members: &'a [Member], item: &Item, seen: &[Seen]) -> Result<Vec<&'a Member>> {
    let found: Vec<&Member> = members
        .iter()
        .zip(seen)
        .filter(|(_, entries)| {
            entries.iter().flatten().any(|entry| {
                entry.name == item.name
                    && entry.is_dir == item.is_dir
                    && (item.id.is_none() || entry.id == item.id)
            })
        })
        .map(|(member, _)| member)
        .collect();
    let named: Vec<&Member> = found
        .iter()
        .copied()
        .filter(|member| item.drives.contains(&member.id))
        .collect();
    // Part of a folder would be left behind if another drive has it by now.
    let grown = item.is_dir && found.len() > named.len();
    if named.is_empty() || named.len() < item.drives.len() || grown {
        return Err(Error::Invalid(format!(
            "{} has changed since it was listed. Refresh and try again.",
            item.name
        )));
    }
    Ok(named)
}

fn expect_free(members: &[Member], seen: &[Seen], name: &str, own: Option<&str>) -> Result<()> {
    if names(seen).any(|taken| same_name(members, taken, name) && Some(taken) != own) {
        return Err(Error::Invalid(format!("{name} already exists there.")));
    }
    Ok(())
}

/// Whether two names lead to the same item on any of the members.
fn same_name(members: &[Member], a: &str, b: &str) -> bool {
    members.iter().any(|member| member.root.same_name(a, b))
}

fn names(seen: &[Seen]) -> impl Iterator<Item = &str> {
    seen.iter()
        .flatten()
        .flatten()
        .map(|entry| entry.name.as_str())
}

enum Act<'a> {
    Rename(&'a str),
    Move(&'a str),
    Trash,
}

/// Makes one change on every drive that holds the item. What is returned still has to
/// be done by id, on the drive it names.
async fn act(
    client: &Client,
    holders: &[&Member],
    item: &Item,
    act: Act<'_>,
) -> Result<Vec<(i64, IdChange)>> {
    let mut left = Vec::new();
    let mut done: Vec<&str> = Vec::new();
    for member in holders {
        let root = &member.root;
        let result = match act {
            Act::Rename(name) => drive::rename(client, root, item, name).await,
            Act::Move(parent) => drive::move_to(client, root, item, parent).await,
            Act::Trash => drive::trash(client, root, item).await,
        };
        match result {
            Ok(change) => left.extend(change.map(|change| (member.id, change))),
            Err(error) if done.is_empty() => return Err(error),
            Err(error) => {
                return Err(Error::Invalid(format!(
                    "{} was changed on {}, but not on {}. {} Refresh and try again.",
                    item.name,
                    done.join(" and "),
                    member.name,
                    error.user_message()
                )))
            }
        }
        done.push(&member.name);
    }
    Ok(left)
}

pub async fn rename(
    client: &Client,
    members: &[Member],
    item: &Item,
    new_name: &str,
) -> Result<Vec<(i64, IdChange)>> {
    if let [only] = members {
        return act(client, &[only], item, Act::Rename(new_name)).await;
    }
    let name = drive::validate_name(new_name)?;
    let seen = look_closely(client, members, &item.parent).await?;
    let holders = holders(members, item, &seen)?;
    if name == item.name {
        return Ok(Vec::new());
    }
    // Changing only the case of a name leads back to the item itself.
    expect_free(members, &seen, name, Some(&item.name))?;
    act(client, &holders, item, Act::Rename(name)).await
}

pub async fn move_to(
    client: &Client,
    members: &[Member],
    item: &Item,
    new_parent: &str,
) -> Result<Vec<(i64, IdChange)>> {
    if let [only] = members {
        return act(client, &[only], item, Act::Move(new_parent)).await;
    }
    if new_parent == item.parent {
        return Ok(Vec::new());
    }
    // Checked before a folder is made for it below.
    if item.is_dir && drive::is_inside(new_parent, &item.path()) {
        return Err(Error::Invalid(
            "A folder cannot be moved into itself.".into(),
        ));
    }
    let here = look_closely(client, members, &item.parent).await?;
    let holders = holders(members, item, &here)?;
    let there = look_closely(client, members, new_parent).await?;
    if there.iter().all(Option::is_none) {
        return Err(missing_folder());
    }
    expect_free(members, &there, &item.name, None)?;

    for (member, seen) in members.iter().zip(&there) {
        if seen.is_none() && holders.iter().any(|holder| holder.id == member.id) {
            drive::make_folder(client, &member.root, new_parent).await?;
        }
    }
    act(client, &holders, item, Act::Move(new_parent)).await
}

pub async fn trash(
    client: &Client,
    members: &[Member],
    item: &Item,
) -> Result<Vec<(i64, IdChange)>> {
    if let [only] = members {
        return act(client, &[only], item, Act::Trash).await;
    }
    let seen = look_closely(client, members, &item.parent).await?;
    act(client, &holders(members, item, &seen)?, item, Act::Trash).await
}

/// Makes a folder on the member with the most room. The others get it once something
/// has to go in it there.
pub async fn create_folder(
    client: &Client,
    members: &[Member],
    parent: &str,
    name: &str,
) -> Result<()> {
    if let [only] = members {
        return drive::create_folder(client, &only.root, parent, name).await;
    }
    let name = drive::validate_name(name)?;
    let (seen, answered) = answers(client, members, parent).await?;
    expect_free(members, &seen, name, None)?;
    let room = room(client, &answered).await;
    let place = room
        .iter()
        .max_by_key(|(_, free)| *free)
        .map_or(&answered[0], |(member, _)| member);
    drive::make_folder(client, &place.root, &drive::join(parent, name)).await
}

pub async fn download(
    client: &Client,
    members: &[Member],
    item: &Item,
    destination: &Path,
) -> Result<Transfer> {
    if let [only] = members {
        return drive::download(client, &only.root, item, destination).await;
    }
    let seen = look_closely(client, members, &item.parent).await?;
    let holders = holders(members, item, &seen)?;
    if holders.len() > 1 {
        expect_no_twins(client, &holders, item).await?;
    }
    let root = Root::combined(holders.iter().map(|member| member.root.clone()));
    drive::download(client, &root, item, destination).await
}

/// A folder can hold a file of the same name on two drives, and a copy of it has room
/// for one. Refused rather than leaving the other out unsaid.
async fn expect_no_twins(client: &Client, holders: &[&Member], item: &Item) -> Result<()> {
    let holders: Vec<Member> = holders.iter().copied().cloned().collect();
    let answers = ask(&holders, |member| {
        let fs = member.root.sync_fs(&item.path(), true);
        drive::list_files(client.clone(), fs)
    })
    .await;
    let mut paths = HashSet::new();
    for files in answers {
        for file in files? {
            if let Some(twin) = paths.replace(file.path.clone()) {
                return Err(Error::Invalid(format!(
                    "{} has {twin} on more than one drive. Rename one of them first, so \
                     that both are downloaded.",
                    item.name
                )));
            }
        }
    }
    Ok(())
}

/// Downloads into a folder, each under a name nothing there has yet.
#[derive(Default)]
pub struct Downloads(Mutex<Vec<Saving>>);

struct Saving {
    path: PathBuf,
    /// Absent until it has started.
    job: Option<u64>,
}

impl Downloads {
    pub async fn start(
        &self,
        client: &Client,
        members: &[Member],
        item: &Item,
        folder: &Path,
    ) -> Result<Transfer> {
        let path = self.reserve(client, &item.name, folder).await;
        let started = download(client, members, item, &path).await;
        let mut saving = self.0.lock().await;
        match &started {
            Ok(transfer) => {
                if let Some(ours) = saving.iter_mut().find(|other| other.path == path) {
                    ours.job = Some(transfer.job);
                }
            }
            Err(_) => saving.retain(|other| other.path != path),
        }
        started
    }

    /// A file appears on disk some time after its download starts, so the names given
    /// out until then are remembered.
    async fn reserve(&self, client: &Client, name: &str, folder: &Path) -> PathBuf {
        let mut saving = self.0.lock().await;
        let mut current = Vec::new();
        for other in saving.drain(..) {
            let finished = match other.job {
                Some(job) => !matches!(client.job_status(job).await, Ok(job) if !job.finished),
                None => false,
            };
            if !finished {
                current.push(other);
            }
        }
        *saving = current;

        // Windows takes names that differ only by case for the same one.
        let key = |path: &Path| path.to_string_lossy().to_lowercase();
        let wanted = platform::current().local_file_name(name);
        let name = drive::unused_name(&wanted, |candidate| {
            let path = folder.join(candidate);
            path.exists() || saving.iter().any(|other| key(&other.path) == key(&path))
        });
        let path = folder.join(name);
        saving.push(Saving {
            path: path.clone(),
            job: None,
        });
        path
    }
}

/// What the members that answered have in a folder, and which ones those are.
async fn answers(
    client: &Client,
    members: &[Member],
    path: &str,
) -> Result<(Vec<Seen>, Vec<Member>)> {
    let mut seen = Vec::new();
    let mut answered = Vec::new();
    let mut failure = None;
    for (member, answer) in members.iter().zip(look(client, members, path).await) {
        match answer {
            Ok(entries) => {
                seen.push(entries);
                answered.push(member.clone());
            }
            Err(error) => failure = Some(error),
        }
    }
    if seen.iter().all(Option::is_none) {
        return Err(failure.unwrap_or_else(missing_folder));
    }
    Ok((seen, answered))
}

/// The free space of each member that says. One without a limit has all the room there is.
async fn room(client: &Client, members: &[Member]) -> Vec<(Member, u64)> {
    let answers = ask(members, |member| {
        let client = client.clone();
        async move { drive::storage(&client, &member.root).await }
    })
    .await;
    members
        .iter()
        .zip(answers)
        .filter_map(|(member, answer)| {
            let free = answer
                .ok()?
                .free
                .map_or(u64::MAX, |free| free.max(0) as u64);
            Some((member.clone(), free))
        })
        .collect()
}

struct Underway {
    job: u64,
    drive: i64,
    path: String,
    size: u64,
}

/// How long what was seen in a folder is good for. Asking again before each of many
/// small files takes longer than sending them.
const VIEW_AGE: Duration = Duration::from_secs(5);

/// What a folder held, and the room on each member, when it was last asked.
struct View {
    members: Vec<i64>,
    parent: String,
    asked: Instant,
    seen: Vec<Seen>,
    /// Left empty for a drive on its own, which leaves nothing to choose.
    room: Vec<(Member, u64)>,
}

impl View {
    async fn ask(client: &Client, members: &[Member], parent: &str) -> Result<Self> {
        let asked = Instant::now();
        let (seen, answered) = answers(client, members, parent).await?;
        let room = if members.len() > 1 {
            room(client, &answered).await
        } else {
            Vec::new()
        };
        Ok(Self {
            members: members.iter().map(|member| member.id).collect(),
            parent: parent.to_owned(),
            asked,
            seen,
            room,
        })
    }

    fn covers(&self, members: &[Member], parent: &str) -> bool {
        self.asked.elapsed() < VIEW_AGE
            && self.parent == parent
            && self
                .members
                .iter()
                .eq(members.iter().map(|member| &member.id))
    }
}

/// Uploads the current view does not show. Without this, several at once would all be
/// sent to the same drive, or be given the same name.
#[derive(Default)]
pub struct Uploads(Mutex<Ledger>);

#[derive(Default)]
struct Ledger {
    underway: Vec<Underway>,
    view: Option<View>,
}

impl Uploads {
    /// Uploads one local file to the member with the most room.
    pub async fn start(
        &self,
        client: &Client,
        members: &[Member],
        parent: &str,
        source: &Path,
    ) -> Result<Transfer> {
        let size = source.metadata().map_or(0, |file| file.len());
        let mut ledger = self.0.lock().await;
        let Ledger { underway, view } = &mut *ledger;

        let view = match view.take_if(|view| view.covers(members, parent)) {
            Some(current) => view.insert(current),
            None => {
                // Whatever has finished by now is in the new view.
                let mut running = Vec::new();
                for upload in underway.drain(..) {
                    if matches!(client.job_status(upload.job).await, Ok(job) if !job.finished) {
                        running.push(upload);
                    }
                }
                *underway = running;
                view.insert(View::ask(client, members, parent).await?)
            }
        };
        // One that failed or was cancelled leaves its name free for another try.
        let wanted = source
            .file_name()
            .map(|name| drive::join(parent, &name.to_string_lossy()));
        if let Some(at) = underway
            .iter()
            .position(|upload| Some(&upload.path) == wanted.as_ref())
        {
            let status = client.job_status(underway[at].job).await;
            if matches!(status, Ok(job) if job.finished && !job.success) {
                underway.remove(at);
            }
        }

        let place = if let [only] = members {
            only.clone()
        } else {
            let mut room = view.room.clone();
            for (member, free) in &mut room {
                let promised: u64 = underway
                    .iter()
                    .filter(|upload| upload.drive == member.id)
                    .map(|upload| upload.size)
                    .sum();
                *free = free.saturating_sub(promised);
            }
            choose(&room, size)?.clone()
        };
        let taken = |name: &str| {
            let path = drive::join(parent, name);
            names(&view.seen).any(|other| same_name(members, other, name))
                || underway.iter().any(|upload| {
                    same_name(members, &upload.path, &path)
                        && members.iter().any(|member| member.id == upload.drive)
                })
        };
        let transfer = drive::upload_beside(client, &place.root, parent, source, taken).await?;
        underway.push(Underway {
            job: transfer.job,
            drive: place.id,
            path: drive::join(parent, &transfer.name),
            size,
        });
        Ok(transfer)
    }

    /// Has the next upload look again, as something in the drives was changed.
    pub async fn look_again(&self) {
        self.0.lock().await.view = None;
    }
}

/// The member with the most room among those that can take a file of this size.
fn choose(room: &[(Member, u64)], size: u64) -> Result<&Member> {
    let fits = |member: &Member| member.root.file_limit().is_none_or(|limit| size <= limit);
    let with_room = || room.iter().filter(|(_, free)| *free >= size);
    if let Some((member, _)) = with_room()
        .filter(|(member, _)| fits(member))
        .max_by_key(|(_, free)| *free)
    {
        return Ok(member);
    }
    let reason = match with_room().next() {
        Some((member, _)) => format!(
            "Only {} has room for this file, but it is larger than that service allows.",
            member.name
        ),
        None => "None of the drives has room for this file. It has to fit on one of them, \
                 as a file cannot be split."
            .into(),
    };
    Err(Error::Invalid(reason))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::Provider;

    fn entry(name: &str, id: &str, is_dir: bool) -> Entry {
        Entry {
            id: Some(id.into()),
            path: name.into(),
            name: name.into(),
            size: 1,
            mime_type: String::new(),
            mod_time: String::new(),
            is_dir,
        }
    }

    fn member(id: i64, provider: Provider) -> Member {
        Member {
            id,
            name: provider.name().into(),
            root: Root::cloud(provider, "remote"),
        }
    }

    #[test]
    fn folders_merge_and_files_stay_apart() {
        let rows = merge(vec![
            (
                1,
                vec![entry("Docs", "a", true), entry("x.txt", "b", false)],
            ),
            (
                2,
                vec![entry("Docs", "c", true), entry("x.txt", "d", false)],
            ),
        ]);
        let shown: Vec<_> = rows
            .iter()
            .map(|row| (row.entry.name.as_str(), row.drives.clone()))
            .collect();
        assert_eq!(
            shown,
            [("Docs", vec![1, 2]), ("x.txt", vec![1]), ("x.txt", vec![2])]
        );
        assert_eq!(rows[0].entry.id, None);
        assert_eq!(rows[2].entry.id.as_deref(), Some("d"));
    }

    #[test]
    fn a_name_one_drive_has_twice_is_not_merged() {
        let rows = merge(vec![
            (1, vec![entry("Docs", "a", true), entry("Docs", "b", true)]),
            (2, vec![entry("Docs", "c", true)]),
        ]);
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().all(|row| row.entry.id.is_some()));
    }

    #[test]
    fn a_file_goes_where_it_fits() {
        const MB: u64 = 1024 * 1024;
        let google = member(1, Provider::Google);
        let boxed = member(2, Provider::Box);
        let room = [(google, 100 * MB), (boxed, 900 * MB)];
        assert_eq!(choose(&room, 50 * MB).unwrap().id, 2);
        // Over what Box takes and more than Google has left.
        assert!(choose(&room, 300 * MB)
            .unwrap_err()
            .to_string()
            .contains("Only Box"));
        assert!(choose(&room, 1000 * MB).is_err());

        let room = [(room[0].0.clone(), 400 * MB), (room[1].0.clone(), 900 * MB)];
        assert_eq!(choose(&room, 300 * MB).unwrap().id, 1);
    }
}
