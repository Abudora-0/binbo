//! File operations on one drive.
//!
//! Drive allows several items with the same name while rclone addresses them by path,
//! so every change first checks that its target is unambiguous and its destination free.
//! An item whose name is shared is picked by its Drive id instead, and changed through
//! Google, since a path would not say which one is meant.

use std::path::Path;

use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::time::{sleep, Duration};

use crate::{
    error::{Error, Result},
    google::Change,
    problem,
    provider::Provider,
    random,
    rclone::client::{Client, Entry},
};

pub use crate::rclone::client::Part;

const MAX_NAME_LENGTH: usize = 255;
/// How much of a text file a preview shows.
pub const TEXT_PREVIEW: u64 = 256 * 1024;

/// The file that holds an empty Backblaze folder open.
const FOLDER_MARKER: &str = ".bzEmpty";
/// Removals go to the trash rather than for good.
const TRASH: &str = "use_trash=true";
/// Leaves Google-native files out, which have no file to copy.
const SKIP_NATIVE: &str = "skip_gdocs=true";
/// Hitting Google's daily upload limit stops the run.
const SYNC: &str = "use_trash=true,stop_on_upload_limit=true";

/// One place files are kept: an account with a service, or a local folder.
#[derive(Debug, Clone)]
struct Place {
    /// Absent for a local folder standing in for a drive.
    provider: Option<Provider>,
    /// The rclone remote, or the folder.
    name: String,
}

impl Place {
    /// `google` holds options only Google Drive has. The other services send what is
    /// removed to their own trash without being asked.
    fn fs(&self, google: &str) -> String {
        match self.provider {
            None => self.name.clone(),
            Some(Provider::Google) if !google.is_empty() => format!("{},{google}:", self.name),
            Some(_) => format!("{}:", self.name),
        }
    }

    fn is(&self, provider: Provider) -> bool {
        self.provider == Some(provider)
    }
}

/// The rclone filesystems used to reach one drive, or several shown as one.
#[derive(Debug, Clone)]
pub struct Root {
    places: Vec<Place>,
}

impl Root {
    pub fn cloud(provider: Provider, remote: &str) -> Self {
        Self {
            places: vec![Place {
                provider: Some(provider),
                name: remote.to_owned(),
            }],
        }
    }

    /// A plain folder standing in for a drive, for tests.
    pub fn local(folder: &Path) -> Self {
        Self {
            places: vec![Place {
                provider: None,
                name: folder.display().to_string(),
            }],
        }
    }

    /// Several drives as one. A new file goes to whichever has the most free space.
    pub fn combined(parts: impl IntoIterator<Item = Root>) -> Self {
        Self {
            places: parts.into_iter().flat_map(|part| part.places).collect(),
        }
    }

    /// Each drive on its own.
    pub fn parts(&self) -> impl Iterator<Item = Root> + '_ {
        self.places.iter().map(|place| Root {
            places: vec![place.clone()],
        })
    }

    pub fn is_combined(&self) -> bool {
        self.places.len() > 1
    }

    fn assemble(&self, google: &str, path: &str) -> String {
        if let [place] = self.places.as_slice() {
            return join_fs(&place.fs(google), path);
        }
        let parts: Vec<String> = self
            .places
            .iter()
            .map(|place| format!("\"{}\"", place.fs(google)))
            .collect();
        format!(
            ":union,create_policy=mfs,upstreams='{}':{path}",
            parts.join(" ")
        )
    }

    /// One folder of the drive as the source or destination of a sync.
    pub fn sync_fs(&self, path: &str, skip_gdocs: bool) -> String {
        if skip_gdocs {
            self.assemble(&format!("{SYNC},{SKIP_NATIVE}"), path)
        } else {
            self.assemble(SYNC, path)
        }
    }

    /// The whole drive, Google-native files included.
    pub fn fs(&self) -> String {
        self.assemble("", "")
    }

    /// Used for every removal, so nothing is ever deleted permanently.
    fn trash_fs(&self) -> String {
        self.assemble(TRASH, "")
    }

    /// The largest file every part of it takes, if there is a limit.
    pub fn file_limit(&self) -> Option<u64> {
        self.places
            .iter()
            .filter_map(|place| place.provider?.file_limit())
            .min()
    }

    /// Whether two names lead to the same item here.
    pub fn same_name(&self, a: &str, b: &str) -> bool {
        let ignores_case = |place: &Place| match place.provider {
            Some(provider) => provider.ignores_case(),
            None => cfg!(windows),
        };
        a == b || (self.places.iter().any(ignores_case) && a.to_lowercase() == b.to_lowercase())
    }

    /// Combined drives never hold Backblaze, so it is all of the drive or none of it.
    pub fn is_backblaze(&self) -> bool {
        self.places
            .iter()
            .any(|place| place.is(Provider::Backblaze))
    }

    pub fn has_google(&self) -> bool {
        self.places.iter().any(|place| place.is(Provider::Google))
    }

    /// Two-way sync needs to know when a file last changed, which MEGA does not keep.
    /// With several drives, one that is silent for a moment would look like removals.
    pub fn supports_two_way(&self) -> bool {
        !self.is_combined() && !self.places.iter().any(|place| place.is(Provider::Mega))
    }

    /// rclone writes to pCloud under a temporary name first. Across several pCloud
    /// drives that name can land on another one, which leaves the old copy behind.
    pub fn supports_mounting(&self) -> bool {
        !self.is_combined() || !self.places.iter().all(|place| place.is(Provider::Pcloud))
    }
}

/// A file or folder as the browser knows it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    /// Folder holding the item, empty for the root.
    pub parent: String,
    pub name: String,
    pub is_dir: bool,
    /// The Google id, sent when another item in the folder has the same name.
    #[serde(default)]
    pub id: Option<String>,
    /// The drives that hold it, sent when several are shown as one.
    #[serde(default)]
    pub drives: Vec<i64>,
}

impl Item {
    pub(crate) fn path(&self) -> String {
        join(&self.parent, &self.name)
    }
}

/// A change to make through Google, because the item's name is shared.
#[derive(Debug, PartialEq, Eq)]
pub struct IdChange {
    pub file: String,
    pub change: Change,
}

#[derive(Debug, Serialize)]
pub struct Transfer {
    pub job: u64,
    /// The name used at the destination, which may have been numbered to avoid a clash.
    pub name: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub finished: bool,
    pub success: bool,
    pub error: String,
    pub bytes: u64,
    pub total_bytes: u64,
}

/// Fields are missing for accounts without a storage limit.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Storage {
    pub total: Option<i64>,
    pub used: Option<i64>,
    pub free: Option<i64>,
}

pub async fn storage(client: &Client, root: &Root) -> Result<Storage> {
    if root.is_backblaze() {
        return Ok(Storage::default());
    }
    client
        .call("operations/about", json!({ "fs": root.fs() }))
        .await
}

pub async fn list(client: &Client, root: &Root, path: &str) -> Result<Vec<Entry>> {
    let mut entries = client.list(&root.fs(), path).await?;
    if root.is_backblaze() {
        entries.retain(|entry| entry.name != FOLDER_MARKER);
    }
    Ok(entries)
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct ListedFile {
    pub path: String,
    pub size: i64,
}

/// Every file below a folder. One that does not exist yet holds none.
pub(crate) async fn list_files(client: Client, fs: String) -> Result<Vec<ListedFile>> {
    let opt = json!({ "recurse": true, "filesOnly": true, "noModTime": true });
    match list_below(&client, fs, opt).await {
        Err(error) if problem::is_missing_folder(&error) => Ok(Vec::new()),
        files => files,
    }
}

/// Every file and folder in a drive, for searching it.
pub async fn everything(client: &Client, root: &Root) -> Result<Vec<Entry>> {
    let mut entries: Vec<Entry> = list_below(client, root.fs(), json!({ "recurse": true })).await?;
    if root.is_backblaze() {
        entries.retain(|entry| entry.name != FOLDER_MARKER);
    }
    Ok(entries)
}

/// A listing of everything below the top of `fs`, run as a job because it can be long.
async fn list_below<T: DeserializeOwned>(
    client: &Client,
    fs: String,
    opt: Value,
) -> Result<Vec<T>> {
    let job = client
        .start_job(
            "operations/list",
            json!({ "fs": fs, "remote": "", "opt": opt, "_config": { "UseListR": true } }),
        )
        .await?;
    loop {
        let mut status: Value = client.call("job/status", json!({ "jobid": job })).await?;
        if status["finished"] != true {
            sleep(Duration::from_millis(300)).await;
            continue;
        }
        if status["success"] != true {
            let reason = status["error"].as_str().unwrap_or_default();
            return Err(Error::Rclone(reason.to_owned()));
        }
        // Nothing at all to list comes back as null.
        let entries: Option<Vec<T>> = serde_json::from_value(status["output"]["list"].take())
            .map_err(|error| Error::Rclone(format!("could not read a listing: {error}")))?;
        return Ok(entries.unwrap_or_default());
    }
}

/// Part of one file's contents, without saving it anywhere.
pub async fn read(
    client: &Client,
    root: &Root,
    path: &str,
    start: u64,
    limit: u64,
) -> Result<Part> {
    let mut failure = Error::Invalid("There is no drive to read from.".into());
    // rclone only reads from one drive at a time, so each is tried for the file.
    for part in root.parts() {
        match client.read(&part.fs(), path, start, limit).await {
            Ok(part) => return Ok(part),
            Err(error) => failure = error,
        }
    }
    Err(failure)
}

#[derive(Debug, Serialize)]
pub struct TextPreview {
    pub text: String,
    pub truncated: bool,
}

/// The start of a file, read as text.
pub fn as_text(part: Part) -> Result<TextPreview> {
    if part.bytes.contains(&0) {
        return Err(Error::Invalid(
            "This file does not hold plain text. Download it to open it.".into(),
        ));
    }
    let truncated = part
        .total
        .is_some_and(|total| total > part.bytes.len() as u64);
    Ok(TextPreview {
        text: String::from_utf8_lossy(&part.bytes).into_owned(),
        truncated,
    })
}

pub async fn create_folder(client: &Client, root: &Root, parent: &str, name: &str) -> Result<()> {
    let name = validate_name(name)?;
    expect_free(client, root, parent, name, None).await?;
    let path = join(parent, name);
    if root.is_backblaze() {
        return mark_folder(client, root, &path).await;
    }
    make_folder(client, root, &path).await
}

/// Backblaze has no empty folders, so one is held open by a file, as its site does.
async fn mark_folder(client: &Client, root: &Root, path: &str) -> Result<()> {
    let empty = std::env::temp_dir().join(format!("binbo-{}", random::hex::<8>()?));
    std::fs::create_dir(&empty)?;
    let result = async {
        std::fs::write(empty.join(FOLDER_MARKER), b"")?;
        run(
            client,
            "operations/copyfile",
            json!({
                "srcFs": empty.display().to_string(),
                "srcRemote": FOLDER_MARKER,
                "dstFs": root.fs(),
                "dstRemote": join(path, FOLDER_MARKER),
            }),
        )
        .await
    }
    .await;
    if let Err(error) = std::fs::remove_dir_all(&empty) {
        log::warn!("could not remove {}: {error}", empty.display());
    }
    result
}

/// Makes a folder and whatever is missing above it. Fine if it is already there.
pub async fn make_folder(client: &Client, root: &Root, path: &str) -> Result<()> {
    run(
        client,
        "operations/mkdir",
        json!({ "fs": root.fs(), "remote": path }),
    )
    .await
}

/// Done here unless the name is shared, in which case the change is handed back to
/// be made by id.
pub async fn rename(
    client: &Client,
    root: &Root,
    item: &Item,
    new_name: &str,
) -> Result<Option<IdChange>> {
    let new_name = validate_name(new_name)?;
    relocate(client, root, item, &item.parent, new_name).await
}

/// Done here unless the name is shared, in which case the change is handed back to
/// be made by id.
pub async fn move_to(
    client: &Client,
    root: &Root,
    item: &Item,
    new_parent: &str,
) -> Result<Option<IdChange>> {
    relocate(client, root, item, new_parent, &item.name).await
}

async fn relocate(
    client: &Client,
    root: &Root,
    item: &Item,
    parent: &str,
    name: &str,
) -> Result<Option<IdChange>> {
    let found = expect_single(client, root, item).await?;
    let from = item.path();
    let to = join(parent, name);
    if from == to {
        return Ok(None);
    }
    if item.is_dir && is_inside(parent, &from) {
        return Err(Error::Invalid(
            "A folder cannot be moved into itself.".into(),
        ));
    }
    // Changing only the case of a name leads back to the item itself.
    let own = (parent == item.parent).then_some(item.name.as_str());
    expect_free(client, root, parent, name, own).await?;

    if let Some(file) = found.shared_id {
        let change = if parent == item.parent {
            Change::Rename(name.to_owned())
        } else {
            Change::Move(folder_id(client, root, parent).await?)
        };
        return Ok(Some(IdChange { file, change }));
    }
    if item.is_dir {
        run(
            client,
            "sync/move",
            json!({
                "srcFs": root.assemble("", &from),
                "dstFs": root.assemble("", &to),
                "createEmptySrcDirs": true,
                "deleteEmptySrcDirs": true,
            }),
        )
        .await
    } else {
        run(
            client,
            "operations/movefile",
            json!({ "srcFs": root.fs(), "srcRemote": from, "dstFs": root.fs(), "dstRemote": to }),
        )
        .await
    }
    .map(|()| None)
}

/// Done here unless the name is shared, in which case the change is handed back to
/// be made by id. Either way the item goes to the Drive trash.
pub async fn trash(client: &Client, root: &Root, item: &Item) -> Result<Option<IdChange>> {
    if let Some(file) = expect_single(client, root, item).await?.shared_id {
        return Ok(Some(IdChange {
            file,
            change: Change::Trash,
        }));
    }
    // Purging a Backblaze folder would delete every version for good. Deleting the
    // files in it only hides them, and the folder goes with the last one.
    let (method, params) = if !item.is_dir {
        (
            "operations/deletefile",
            json!({ "fs": root.trash_fs(), "remote": item.path() }),
        )
    } else if root.is_backblaze() {
        (
            "operations/delete",
            json!({ "fs": join_fs(&root.trash_fs(), &item.path()) }),
        )
    } else {
        (
            "operations/purge",
            json!({ "fs": root.trash_fs(), "remote": item.path() }),
        )
    };
    run(client, method, params).await.map(|()| None)
}

/// Uploads one local file, numbered if its name is `taken`. Nothing is ever replaced.
pub async fn upload_beside(
    client: &Client,
    root: &Root,
    parent: &str,
    source: &Path,
    taken: impl Fn(&str) -> bool,
) -> Result<Transfer> {
    let (Some(folder), Some(file_name)) = (source.parent(), source.file_name()) else {
        return Err(Error::Invalid("Choose a file to upload.".into()));
    };
    if !source.is_file() {
        return Err(Error::Invalid(format!(
            "{} is not a file.",
            source.display()
        )));
    }
    let file_name = file_name.to_string_lossy();
    let name = unused_name(&file_name, taken);

    let job = client
        .start_job(
            "operations/copyfile",
            json!({
                "srcFs": folder.display().to_string(),
                "srcRemote": file_name,
                "dstFs": root.fs(),
                "dstRemote": join(parent, &name),
                // Covers a file that appears between the listing and the upload.
                "_config": { "IgnoreExisting": true },
            }),
        )
        .await?;
    Ok(Transfer { job, name })
}

/// `destination` is the path of the file or folder to write.
pub async fn download(
    client: &Client,
    root: &Root,
    item: &Item,
    destination: &Path,
) -> Result<Transfer> {
    let Found { entry, shared_id } = expect_single(client, root, item).await?;

    if item.is_dir && shared_id.is_some() {
        return Err(Error::Invalid(format!(
            "Several folders here are called {}. Rename this one first, then download it.",
            item.name
        )));
    }
    let (Some(folder), Some(name)) = (destination.parent(), destination.file_name()) else {
        return Err(Error::Invalid("Choose where to save it.".into()));
    };
    let name = name.to_string_lossy().into_owned();
    if item.is_dir {
        let job = client
            .start_job(
                "sync/copy",
                json!({
                    "srcFs": root.assemble(SKIP_NATIVE, &item.path()),
                    "dstFs": destination.display().to_string(),
                    "createEmptySrcDirs": true,
                }),
            )
            .await?;
        return Ok(Transfer { job, name });
    }

    if entry.size < 0 {
        return Err(Error::Invalid(
            "Google-native files open in your browser.".into(),
        ));
    }
    let job = match shared_id {
        Some(file) => {
            // A shortcut's id names the file it points to first.
            let target = file.split('\t').next().unwrap_or_default();
            // rclone splits this at forward slashes to find the folder.
            let path = destination.display().to_string().replace('\\', "/");
            client
                .start_job(
                    "backend/command",
                    json!({ "command": "copyid", "fs": root.fs(), "arg": [target, path] }),
                )
                .await?
        }
        None => {
            client
                .start_job(
                    "operations/copyfile",
                    json!({
                        "srcFs": root.fs(),
                        "srcRemote": item.path(),
                        "dstFs": folder.display().to_string(),
                        "dstRemote": name,
                    }),
                )
                .await?
        }
    };
    Ok(Transfer { job, name })
}

pub async fn progress(client: &Client, job: u64) -> Result<Progress> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Stats {
        #[serde(default)]
        bytes: u64,
        #[serde(default)]
        total_bytes: u64,
    }
    let status = client.job_status(job).await?;
    let stats: Stats = client
        .call("core/stats", json!({ "group": format!("job/{job}") }))
        .await?;
    Ok(Progress {
        finished: status.finished,
        success: status.success,
        error: problem::describe(&status.error),
        bytes: stats.bytes,
        total_bytes: stats.total_bytes,
    })
}

async fn run(client: &Client, method: &str, params: Value) -> Result<()> {
    client.call::<Value>(method, params).await?;
    Ok(())
}

struct Found {
    entry: Entry,
    /// The Drive id to act on, when another item here has the same name.
    shared_id: Option<String>,
}

async fn expect_single(client: &Client, root: &Root, item: &Item) -> Result<Found> {
    let entries = client.list(&root.fs(), &item.parent).await?;
    let found = find_single(entries, item)?;
    if found.shared_id.is_some() && !root.has_google() {
        return Err(Error::Invalid(format!(
            "Several items here are called {}. Rename one on the service's own website first.",
            item.name
        )));
    }
    Ok(found)
}

fn find_single(entries: Vec<Entry>, item: &Item) -> Result<Found> {
    let matches: Vec<Entry> = entries
        .into_iter()
        .filter(|entry| entry.name == item.name && entry.is_dir == item.is_dir)
        .collect();
    let shared = matches.len() > 1;
    let entry = match &item.id {
        Some(id) => matches
            .into_iter()
            .find(|entry| entry.id.as_ref() == Some(id)),
        // Without an id there is no telling which one was meant.
        None if shared => {
            return Err(Error::Invalid(format!(
                "Several items here are called {}. Refresh and try again.",
                item.name
            )))
        }
        None => matches.into_iter().next(),
    };
    let entry = entry.ok_or_else(|| {
        Error::Invalid(format!(
            "{} is no longer there. Refresh and try again.",
            item.name
        ))
    })?;
    let shared_id = if shared { entry.id.clone() } else { None };
    Ok(Found { entry, shared_id })
}

/// The Drive id of a folder, or `None` for the top of the drive.
async fn folder_id(client: &Client, root: &Root, path: &str) -> Result<Option<String>> {
    if path.is_empty() {
        return Ok(None);
    }
    let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
    let folder = Item {
        parent: parent.to_owned(),
        name: name.to_owned(),
        is_dir: true,
        id: None,
        drives: Vec::new(),
    };
    let entry = expect_single(client, root, &folder).await?.entry;
    entry
        .id
        .map(Some)
        .ok_or_else(|| Error::Invalid(format!("{name} is not a folder in the drive.")))
}

async fn expect_free(
    client: &Client,
    root: &Root,
    parent: &str,
    name: &str,
    own: Option<&str>,
) -> Result<()> {
    let entries = client.list(&root.fs(), parent).await?;
    if entries
        .iter()
        .any(|entry| root.same_name(&entry.name, name) && Some(entry.name.as_str()) != own)
    {
        return Err(Error::Invalid(format!("{name} already exists there.")));
    }
    Ok(())
}

pub(crate) fn validate_name(name: &str) -> Result<&str> {
    let name = name.trim();
    if name.is_empty() || name == "." || name == ".." {
        return Err(Error::Invalid("Enter a name.".into()));
    }
    if name.contains('/') {
        return Err(Error::Invalid("A name cannot contain /.".into()));
    }
    if name.chars().count() > MAX_NAME_LENGTH {
        return Err(Error::Invalid("That name is too long.".into()));
    }
    Ok(name)
}

/// `report.pdf` becomes `report (2).pdf`, and so on, until the name is free.
pub(crate) fn unused_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(name) {
        return name.to_owned();
    }
    let (stem, extension) = match name.rfind('.') {
        Some(dot) if dot > 0 => name.split_at(dot),
        _ => (name, ""),
    };
    (2..)
        .map(|number| format!("{stem} ({number}){extension}"))
        .find(|candidate| !taken(candidate))
        .expect("an unbounded range always yields a free name")
}

pub(crate) fn join(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_owned()
    } else {
        format!("{parent}/{name}")
    }
}

fn join_fs(fs: &str, path: &str) -> String {
    if fs.ends_with(':') {
        format!("{fs}{path}")
    } else {
        format!("{fs}/{path}")
    }
}

pub(crate) fn is_inside(path: &str, folder: &str) -> bool {
    path == folder
        || path
            .strip_prefix(folder)
            .is_some_and(|rest| rest.starts_with('/'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, is_dir: bool) -> Entry {
        Entry {
            id: None,
            path: name.into(),
            name: name.into(),
            size: 1,
            mime_type: String::new(),
            mod_time: String::new(),
            is_dir,
        }
    }

    fn item(name: &str) -> Item {
        Item {
            parent: String::new(),
            name: name.into(),
            is_dir: false,
            id: None,
            drives: Vec::new(),
        }
    }

    #[test]
    fn refuses_to_guess_between_duplicate_names() {
        let twins = vec![entry("a.txt", false), entry("a.txt", false)];
        assert!(find_single(twins, &item("a.txt")).is_err());
    }

    #[test]
    fn picks_a_shared_name_by_its_id() {
        let with_id = |id: &str| Entry {
            id: Some(id.into()),
            ..entry("a.txt", false)
        };
        let twins = vec![with_id("one"), with_id("two")];
        let wanted = Item {
            id: Some("two".into()),
            ..item("a.txt")
        };
        let found = find_single(twins.clone(), &wanted).unwrap();
        assert_eq!(found.shared_id.as_deref(), Some("two"));

        let single = find_single(vec![with_id("one")], &item("a.txt")).unwrap();
        assert_eq!(single.shared_id, None);

        let gone = Item {
            id: Some("three".into()),
            ..item("a.txt")
        };
        assert!(find_single(twins, &gone).is_err());
    }

    #[test]
    fn tells_a_file_from_a_folder_with_the_same_name() {
        let pair = vec![entry("a", true), entry("a", false)];
        assert!(!find_single(pair, &item("a")).unwrap().entry.is_dir);
    }

    #[test]
    fn numbers_a_name_that_is_taken() {
        let taken = ["report.pdf", "report (2).pdf", ".env", "notes"];
        let free = |name| unused_name(name, |candidate| taken.contains(&candidate));
        assert_eq!(free("report.pdf"), "report (3).pdf");
        assert_eq!(free(".env"), ".env (2)");
        assert_eq!(free("notes"), "notes (2)");
        assert_eq!(free("new.txt"), "new.txt");
    }

    #[test]
    fn knows_when_a_folder_is_inside_another() {
        assert!(is_inside("a/b", "a"));
        assert!(is_inside("a", "a"));
        assert!(!is_inside("ab", "a"));
        assert!(!is_inside("", "a"));
    }

    #[test]
    fn google_removals_always_ask_for_the_trash() {
        let root = Root::cloud(Provider::Google, "gd_1");
        assert_eq!(root.trash_fs(), "gd_1,use_trash=true:");
        assert_eq!(
            root.sync_fs("Thesis", true),
            "gd_1,use_trash=true,stop_on_upload_limit=true,skip_gdocs=true:Thesis"
        );
        assert_eq!(
            root.sync_fs("", false),
            "gd_1,use_trash=true,stop_on_upload_limit=true:"
        );
        assert!(root.sync_fs("University ", false).ends_with(":University "));
    }

    #[test]
    fn several_drives_become_one_filesystem() {
        let google = Root::cloud(Provider::Google, "gd_1");
        let mega = Root::cloud(Provider::Mega, "mg_2");
        let both = Root::combined([google.clone(), mega.clone()]);
        assert_eq!(
            both.trash_fs(),
            r#":union,create_policy=mfs,upstreams='"gd_1,use_trash=true:" "mg_2:"':"#
        );
        assert_eq!(
            both.assemble("", "My files/a"),
            r#":union,create_policy=mfs,upstreams='"gd_1:" "mg_2:"':My files/a"#
        );
        assert!(both.is_combined() && both.has_google() && both.supports_mounting());
        assert!(!both.supports_two_way() && !mega.supports_two_way());

        let parts: Vec<String> = both.parts().map(|part| part.fs()).collect();
        assert_eq!(parts, ["gd_1:", "mg_2:"]);
        assert!(!google.same_name("a.txt", "A.txt") && !both.same_name("a.txt", "A.txt"));
        let koofr = Root::cloud(Provider::Koofr, "kf");
        assert!(koofr.same_name("a.txt", "A.txt") && !koofr.same_name("a.txt", "b.txt"));
        assert!(koofr.supports_two_way());
        let pcloud = || Root::cloud(Provider::Pcloud, "pc");
        assert!(pcloud().supports_two_way() && pcloud().supports_mounting());
        assert!(!Root::combined([pcloud(), pcloud()]).supports_mounting());
    }
}
