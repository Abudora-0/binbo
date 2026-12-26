//! Files on their way between the phone's storage and a drive. Other apps cannot see
//! this folder, and what is left in it is cleared at the next start.

use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::{
    error::{Error, Result},
    random,
};

pub struct Staging(PathBuf);

impl Staging {
    pub fn new(cache: &Path) -> Self {
        let root = cache.join("transfer");
        if let Err(error) = fs::remove_dir_all(&root) {
            if error.kind() != std::io::ErrorKind::NotFound {
                log::warn!("could not clear the old transfers: {error}");
            }
        }
        Self(root)
    }

    /// A folder of its own, so two files of one name never meet.
    pub fn folder(&self, purpose: Purpose) -> Result<PathBuf> {
        let folder = self.0.join(purpose.name()).join(random::hex::<8>()?);
        fs::create_dir_all(&folder)?;
        Ok(folder)
    }

    /// Only files in here are saved, opened or deleted for the webview.
    pub fn expect_inside(&self, file: &Path) -> Result<PathBuf> {
        let root = self.0.canonicalize()?;
        let found = file.canonicalize()?;
        if !found.starts_with(&root) || !found.is_file() {
            return Err(Error::Invalid(
                "That file is not one Binbo is moving.".into(),
            ));
        }
        Ok(file.to_path_buf())
    }

    pub fn discard(&self, file: &Path) -> Result<()> {
        fs::remove_file(self.expect_inside(file)?)?;
        // The folder was made for this one file.
        if let Some(folder) = file.parent() {
            let _ = fs::remove_dir(folder);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Purpose {
    Upload,
    Open,
    Save,
}

impl Purpose {
    fn name(self) -> &'static str {
        match self {
            Self::Upload => "upload",
            Self::Open => "open",
            Self::Save => "save",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_to_its_own_folder() {
        let cache = tempfile::tempdir().unwrap();
        let outside = cache.path().join("secret.txt");
        fs::write(&outside, "x").unwrap();
        let staging = Staging::new(cache.path());
        let folder = staging.folder(Purpose::Open).unwrap();
        let file = folder.join("a.txt");
        fs::write(&file, "x").unwrap();

        assert!(staging.expect_inside(&file).is_ok());
        assert!(staging.expect_inside(&outside).is_err());
        assert!(staging
            .expect_inside(&folder.join("../../../secret.txt"))
            .is_err());
        assert!(staging.discard(&outside).is_err());
        staging.discard(&file).unwrap();
        assert!(!folder.exists());
        assert!(outside.exists());
    }
}
