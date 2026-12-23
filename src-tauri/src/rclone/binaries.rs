//! Which rclone to run: the one installed with Binbo, or a newer one it has since
//! downloaded for itself.

use std::{
    fmt, fs,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Mutex, PoisonError},
    time::Duration,
};

use tokio::{process::Command, time::timeout};

use super::engine::without_rclone_settings;
use crate::{
    error::{Error, Result},
    platform,
};

const PREFIX: &str = "rclone-";
const REJECTED: &str = "rejected";
const VERSION_TIMEOUT: Duration = Duration::from_secs(15);

/// A stable release. Betas have more to their number and are never used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version([u32; 3]);

impl Version {
    pub fn parse(text: &str) -> Option<Self> {
        let numbers: Option<Vec<u32>> = text
            .trim()
            .trim_start_matches('v')
            .split('.')
            .map(|part| part.parse().ok())
            .collect();
        Some(Self(numbers?.try_into().ok()?))
    }

    /// A new major version may change anything, so that takes a new Binbo.
    pub fn same_major(self, other: Self) -> bool {
        self.0[0] == other.0[0]
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [major, minor, patch] = self.0;
        write!(f, "{major}.{minor}.{patch}")
    }
}

pub struct Binaries {
    installed: PathBuf,
    /// Holds the downloaded ones, and a mark for each that did not work out.
    downloads: Option<PathBuf>,
    current: Mutex<PathBuf>,
}

impl Binaries {
    pub fn new(installed: PathBuf, downloads: PathBuf) -> Self {
        Self {
            current: Mutex::new(installed.clone()),
            installed,
            downloads: Some(downloads),
        }
    }

    /// Always runs this one.
    pub fn only(binary: PathBuf) -> Self {
        Self {
            current: Mutex::new(binary.clone()),
            installed: binary,
            downloads: None,
        }
    }

    pub fn installed(&self) -> &Path {
        &self.installed
    }

    pub fn downloads(&self) -> Option<&Path> {
        self.downloads.as_deref()
    }

    /// The one in use, which commands beside the daemon have to match.
    pub fn current(&self) -> PathBuf {
        self.current
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Settles on the newest and clears away the others. Only while none is running.
    pub async fn choose(&self) -> PathBuf {
        let newest = self.newest().await;
        for (_, path) in self.downloaded() {
            if path != newest {
                if let Err(error) = fs::remove_file(&path) {
                    log::warn!("could not remove {}: {error}", path.display());
                }
            }
        }
        *self.current.lock().unwrap_or_else(PoisonError::into_inner) = newest.clone();
        newest
    }

    async fn newest(&self) -> PathBuf {
        let Some((version, path)) = self.downloaded().into_iter().max() else {
            return self.installed.clone();
        };
        // An update of Binbo may have brought a newer one.
        match version_of(&self.installed).await {
            Ok(installed) if installed >= version => self.installed.clone(),
            _ => path,
        }
    }

    /// Whether a restart would bring a newer one into use.
    pub async fn has_newer(&self) -> bool {
        let current = self.current();
        match self.downloaded().into_iter().max() {
            Some((version, path)) if path != current => {
                version_of(&current).await.is_ok_and(|used| version > used)
            }
            _ => false,
        }
    }

    /// Whether this version is newer than all there is here, and has not failed before.
    pub async fn wants(&self, version: Version) -> Result<bool> {
        let Some(folder) = &self.downloads else {
            return Ok(false);
        };
        let installed = version_of(&self.installed).await?;
        Ok(version > installed
            && version.same_major(installed)
            && self.downloaded().iter().all(|(other, _)| version > *other)
            && !mark(folder, version).exists())
    }

    /// Keeps a downloaded one, to be used from the next start of the engine.
    pub fn accept(&self, version: Version, from: &Path) -> Result<()> {
        if let Some(folder) = &self.downloads {
            fs::rename(from, binary(folder, version))?;
        }
        Ok(())
    }

    /// Never tries this version again.
    pub fn reject(&self, version: Version) -> Result<()> {
        if let Some(folder) = &self.downloads {
            fs::write(mark(folder, version), "")?;
            // Gone already when it was never kept.
            let _ = fs::remove_file(binary(folder, version));
        }
        Ok(())
    }

    /// Stops using a downloaded one that keeps failing. False when it is not one.
    pub fn give_up_current(&self) -> bool {
        let current = self.current();
        let found = self
            .downloaded()
            .into_iter()
            .find(|(_, path)| *path == current);
        let Some((version, _)) = found else {
            return false;
        };
        log::warn!("rclone {version} keeps failing, going back to the one Binbo came with");
        match self.reject(version) {
            Ok(()) => true,
            Err(error) => {
                log::warn!("could not set it aside: {error}");
                false
            }
        }
    }

    fn downloaded(&self) -> Vec<(Version, PathBuf)> {
        let Some(folder) = &self.downloads else {
            return Vec::new();
        };
        let Ok(files) = fs::read_dir(folder) else {
            return Vec::new();
        };
        files
            .flatten()
            .filter_map(|file| {
                let path = file.path();
                let version = Version::parse(path.file_stem()?.to_str()?.strip_prefix(PREFIX)?)?;
                let usable = path == binary(folder, version) && !mark(folder, version).exists();
                usable.then_some((version, path))
            })
            .collect()
    }
}

fn binary(folder: &Path, version: Version) -> PathBuf {
    folder.join(format!("{PREFIX}{version}{}", std::env::consts::EXE_SUFFIX))
}

fn mark(folder: &Path, version: Version) -> PathBuf {
    folder.join(format!("{PREFIX}{version}.{REJECTED}"))
}

/// rclone on its own, away from any config or drive.
pub fn plain_command(binary: &Path) -> Command {
    let mut command = Command::new(binary);
    without_rclone_settings(&mut command);
    command
        // An empty path keeps the config in memory.
        .args(["--config", ""])
        .stdin(Stdio::null())
        .kill_on_drop(true);
    platform::current().prepare_child(&mut command);
    command
}

pub async fn version_of(binary: &Path) -> Result<Version> {
    let mut command = plain_command(binary);
    command.arg("version");
    let output = timeout(VERSION_TIMEOUT, command.output())
        .await
        .map_err(|_| Error::Rclone("did not say its version".into()))??;
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines()
        .next()
        .and_then(|line| Version::parse(line.strip_prefix("rclone ")?))
        .ok_or_else(|| Error::Rclone("has no version that can be read".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_stable_versions_only() {
        let version = |text| Version::parse(text).unwrap();
        assert_eq!(version("v1.76.1").to_string(), "1.76.1");
        assert!(version("1.77.0") > version("1.76.10"));
        assert!(version("1.100.0") > version("1.99.9"));
        assert!(!version("2.0.0").same_major(version("1.99.0")));
        for other in ["", "1.77", "1.77.0-beta.10947.8c7410122", "1.77.0.1", "abc"] {
            assert_eq!(Version::parse(other), None, "{other}");
        }
    }

    #[tokio::test]
    async fn a_version_that_failed_is_not_used_again() {
        let folder = tempfile::tempdir().unwrap();
        let binaries = Binaries::new("installed".into(), folder.path().into());
        let version = Version::parse("1.77.0").unwrap();
        fs::write(folder.path().join("fresh"), "").unwrap();
        fs::write(folder.path().join("rclone-notes.txt"), "").unwrap();

        binaries
            .accept(version, &folder.path().join("fresh"))
            .unwrap();
        assert_eq!(binaries.downloaded().len(), 1);

        binaries.reject(version).unwrap();
        assert!(binaries.downloaded().is_empty());
        assert!(!binaries.has_newer().await);
        // The installed one is all there is, so there is nothing to go back to.
        assert!(!binaries.give_up_current());
    }
}
