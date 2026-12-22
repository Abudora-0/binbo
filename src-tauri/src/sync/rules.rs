//! Which folder pairs are safe to save.

use std::path::{Component, Path, PathBuf};

use super::{Mode, Pair, Settings};
use crate::{
    error::{Error, Result},
    platform,
};

/// Returns the settings with tidied paths, or why they cannot be used.
/// `id` is the pair being edited, `private` is Binbo's own data folder, and
/// `same_drive` tells which accounts reach files of the pair's own.
pub fn check(
    settings: &Settings,
    id: Option<i64>,
    others: &[Pair],
    private: &Path,
    same_drive: impl Fn(i64) -> bool,
) -> Result<Settings> {
    let local = local_folder(&settings.local_path)?;
    let remote = remote_folder(&settings.remote_path)?;
    let shown = local.display();

    if local.exists() && !local.is_dir() {
        return refuse(format!("{shown} is not a folder."));
    }
    if overlaps(&local, private) {
        return refuse(format!("{shown} holds Binbo's own data."));
    }
    match settings.mode {
        Mode::OneWayUp => {
            if !local.is_dir() {
                return refuse(format!(
                    "Binbo cannot find {shown}. If it is on a drive that is not connected, \
                     connect it first."
                ));
            }
            if remote.is_empty() {
                return refuse(
                    "Choose a folder inside the drive. Sending to the whole drive would move \
                     everything else there to the trash.",
                );
            }
        }
        Mode::OneWayDown => safe_to_change(&local)?,
        Mode::TwoWay => {
            if !local.is_dir() {
                return refuse(format!(
                    "Binbo cannot find {shown}. If it is on a drive that is not connected, \
                     connect it first."
                ));
            }
            if remote.is_empty() {
                return refuse(
                    "Choose a folder inside the drive. Two-way sync does not cover a whole drive.",
                );
            }
            safe_to_change(&local)?;
        }
    }

    for other in others.iter().filter(|other| Some(other.id) != id) {
        let theirs = &other.settings;
        let writes_local = settings.mode.writes_local() || theirs.mode.writes_local();
        if writes_local && overlaps(&local, Path::new(&theirs.local_path)) {
            return refuse(format!(
                "{shown} shares files with the pair for {}. A folder that a pair changes \
                 cannot belong to a second pair.",
                theirs.local_path
            ));
        }
        if (settings.mode.writes_drive() || theirs.mode.writes_drive())
            && same_drive(theirs.account_id)
            && remote_overlaps(&remote, &theirs.remote_path)
        {
            return refuse(format!(
                "/{remote} shares files with the pair for /{}. A folder that a pair changes \
                 cannot belong to a second pair.",
                theirs.remote_path
            ));
        }
    }

    Ok(Settings {
        local_path: local.display().to_string(),
        remote_path: remote,
        // Google files have no local copy that could be sent back.
        skip_gdocs: settings.skip_gdocs || settings.mode == Mode::TwoWay,
        ..settings.clone()
    })
}

fn refuse<T>(reason: impl Into<String>) -> Result<T> {
    Err(Error::Invalid(reason.into()))
}

/// Whether Binbo may remove files here without putting the PC at risk.
fn safe_to_change(local: &Path) -> Result<()> {
    let platform = platform::current();
    if let Some(drive) = local.ancestors().last().filter(|drive| !drive.exists()) {
        return refuse(format!(
            "The drive {} is not connected. Connect it, then try again.",
            drive.display()
        ));
    }
    if !platform.has_recycle_bin(local) {
        return refuse(
            "This kind of sync needs a folder on an internal drive, so that removed files \
             can go to the Recycle Bin.",
        );
    }
    if platform
        .system_folders()
        .iter()
        .any(|folder| overlaps(local, folder))
    {
        return refuse(format!(
            "{} belongs to Windows or installed programs.",
            local.display()
        ));
    }
    Ok(())
}

fn local_folder(path: &str) -> Result<PathBuf> {
    let path = Path::new(path.trim());
    let relative = path
        .components()
        .any(|part| matches!(part, Component::ParentDir | Component::CurDir));
    if !path.is_absolute() || relative {
        return refuse("Choose a folder on this PC.");
    }
    if !path
        .components()
        .any(|part| matches!(part, Component::Normal(_)))
    {
        return refuse("Choose a folder, not a whole drive.");
    }
    Ok(path.components().collect())
}

/// A drive may allow spaces at the ends of a name, so only the slashes are removed.
fn remote_folder(path: &str) -> Result<String> {
    let path = if path.trim().is_empty() {
        ""
    } else {
        path.trim_matches('/')
    };
    if !path.is_empty() && path.split('/').any(|part| matches!(part, "" | "." | "..")) {
        return refuse("That folder path in the drive is not valid.");
    }
    Ok(path.to_owned())
}

/// Whether one folder is, or is inside, the other. Windows ignores letter case.
fn overlaps(a: &Path, b: &Path) -> bool {
    let parts = |path: &Path| -> Vec<String> {
        path.components()
            .map(|part| part.as_os_str().to_string_lossy().to_lowercase())
            .collect()
    };
    let (a, b) = (parts(a), parts(b));
    a.starts_with(&b) || b.starts_with(&a)
}

fn remote_overlaps(a: &str, b: &str) -> bool {
    let inside = |path: &str, folder: &str| {
        folder.is_empty()
            || path
                .strip_prefix(folder)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    inside(a, b) || inside(b, a)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::Schedule;

    fn settings(local: &Path, remote: &str, mode: Mode) -> Settings {
        Settings {
            account_id: 1,
            local_path: local.display().to_string(),
            remote_path: remote.into(),
            mode,
            skip_gdocs: true,
            schedule: Schedule::Manual,
        }
    }

    fn pair(id: i64, settings: Settings) -> Pair {
        Pair {
            id,
            settings,
            enabled: true,
            reviewed_at: None,
            last_run_at: None,
            last_status: None,
        }
    }

    fn private() -> &'static Path {
        Path::new(r"C:\Users\someone\AppData\Local\app.binbo.desktop")
    }

    #[test]
    fn tidies_paths() {
        let folder = tempfile::tempdir().unwrap();
        let mut wanted = settings(folder.path(), "/Thesis/", Mode::OneWayUp);
        wanted.local_path.push('\\');
        let tidy = check(&wanted, None, &[], private(), |id| id == 1).unwrap();
        assert_eq!(tidy.local_path, folder.path().display().to_string());
        assert_eq!(tidy.remote_path, "Thesis");
    }

    #[test]
    fn keeps_spaces_in_drive_folder_names() {
        let folder = tempfile::tempdir().unwrap();
        let wanted = settings(folder.path(), "/University /Notes ", Mode::OneWayUp);
        let tidy = check(&wanted, None, &[], private(), |id| id == 1).unwrap();
        assert_eq!(tidy.remote_path, "University /Notes ");
    }

    #[test]
    fn refuses_paths_that_could_destroy_things() {
        let folder = tempfile::tempdir().unwrap();
        let missing = folder.path().join("gone");
        let cases = [
            settings(Path::new(r"C:\"), "Thesis", Mode::OneWayDown),
            settings(Path::new("Documents"), "Thesis", Mode::OneWayUp),
            settings(&folder.path().join(".."), "Thesis", Mode::OneWayUp),
            settings(&missing, "Thesis", Mode::OneWayUp),
            settings(folder.path(), "", Mode::OneWayUp),
            settings(folder.path(), "  ", Mode::OneWayUp),
            settings(folder.path(), "a/../b", Mode::OneWayUp),
            settings(private(), "Thesis", Mode::OneWayDown),
            settings(Path::new(r"C:\Windows\Temp"), "Thesis", Mode::OneWayDown),
        ];
        for case in cases {
            assert!(
                check(&case, None, &[], private(), |id| id == 1).is_err(),
                "{case:?}"
            );
        }
    }

    #[test]
    fn refuses_pairs_that_would_fight_over_a_folder() {
        let folder = tempfile::tempdir().unwrap();
        let inner = folder.path().join("inner");
        std::fs::create_dir(&inner).unwrap();
        let existing = [pair(1, settings(folder.path(), "Backup", Mode::OneWayUp))];
        let try_new = |new| check(&new, None, &existing, private(), |id| id == 1);

        // Two uploads may read the same folder, but not write the same one.
        assert!(try_new(settings(&inner, "Other", Mode::OneWayUp)).is_ok());
        assert!(try_new(settings(&inner, "Backup/sub", Mode::OneWayUp)).is_err());
        assert!(try_new(settings(&inner, "Other", Mode::OneWayDown)).is_err());
        // On an unrelated drive the same folder is free.
        let backup = settings(&inner, "Backup", Mode::OneWayUp);
        assert!(check(&backup, None, &existing, private(), |_| false).is_ok());
        // Editing a pair does not clash with itself.
        assert!(check(
            &existing[0].settings,
            Some(1),
            &existing,
            private(),
            |id| id == 1
        )
        .is_ok());
    }

    #[test]
    fn holds_two_way_pairs_to_both_sets_of_rules() {
        let folder = tempfile::tempdir().unwrap();
        let mut wanted = settings(folder.path(), "Thesis", Mode::TwoWay);
        wanted.skip_gdocs = false;
        assert!(
            check(&wanted, None, &[], private(), |id| id == 1)
                .unwrap()
                .skip_gdocs
        );

        let whole_drive = settings(folder.path(), "", Mode::TwoWay);
        assert!(check(&whole_drive, None, &[], private(), |id| id == 1).is_err());
        let missing = settings(&folder.path().join("gone"), "Thesis", Mode::TwoWay);
        assert!(check(&missing, None, &[], private(), |id| id == 1).is_err());

        let existing = [pair(1, wanted)];
        let reader = settings(folder.path(), "Other", Mode::OneWayUp);
        assert!(check(&reader, None, &existing, private(), |id| id == 1).is_err());
    }

    #[test]
    fn compares_local_folders_ignoring_case() {
        assert!(overlaps(Path::new(r"D:\Work\a"), Path::new(r"d:\work")));
        assert!(!overlaps(Path::new(r"D:\Workshop"), Path::new(r"D:\Work")));
    }
}
