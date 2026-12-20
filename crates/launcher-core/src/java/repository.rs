//! User registrations and managed runtimes live outside game-controlled directories.
use super::{
    Candidate, Java,
    constraints::{arch, os},
};
use crate::{
    Error, Result,
    install::Installer,
    manifest::{JavaVersion, Platform},
    segment,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug)]
pub struct JavaRepository {
    root: PathBuf,
}

#[derive(Serialize, Deserialize)]
struct Receipt {
    home: PathBuf,
    build: String,
    version: String,
    fingerprint: String,
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

impl JavaRepository {
    /// Use a private, trusted application data directory.
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }
    fn platform_dir(&self) -> PathBuf {
        self.root.join(format!(
            "{}-{}",
            std::env::consts::OS,
            std::env::consts::ARCH
        ))
    }
    pub fn registered(&self) -> Result<BTreeSet<PathBuf>> {
        let path = self.root.join("homes.json");
        if !path.try_exists()? {
            return Ok(BTreeSet::new());
        }
        read_json(&path)
    }
    fn save(&self, homes: &BTreeSet<PathBuf>) -> Result<()> {
        fs::create_dir_all(&self.root)?;
        let tmp = tempfile::NamedTempFile::new_in(&self.root)?;
        serde_json::to_writer(tmp.as_file(), homes)?;
        tmp.as_file().sync_all()?;
        tmp.persist(self.root.join("homes.json"))
            .map_err(|e| e.error)?;
        Ok(())
    }
    pub fn register(&self, home: &Path) -> Result<Java> {
        let home = home.canonicalize()?;
        let java = Java::inspect(&home)?;
        let mut homes = self.registered()?;
        if homes.insert(home) {
            self.save(&homes)?
        }
        Ok(java)
    }
    /// Forget a registration even if the original directory has disappeared.
    pub fn unregister(&self, home: &Path) -> Result<bool> {
        let mut homes = self.registered()?;
        let changed = homes.remove(&home.canonicalize().unwrap_or_else(|_| home.to_owned()));
        if changed {
            self.save(&homes)?
        }
        Ok(changed)
    }

    pub fn discover(&self) -> Result<Vec<Java>> {
        let mut homes: Vec<_> = self.registered()?.into_iter().collect();
        let dir = self.platform_dir();
        if dir.try_exists()? {
            for entry in fs::read_dir(dir)? {
                let entry = entry?;
                if entry.file_type()?.is_dir()
                    && !entry.file_name().to_string_lossy().starts_with('.')
                    && let Ok((home, _)) = managed_home(&entry.path())
                {
                    homes.push(home);
                }
            }
        }
        Ok(Java::discover(&homes))
    }

    /// Remove only an installation identified by its managed Java executable.
    pub fn uninstall(&self, java: &Java) -> Result<()> {
        let binary = java.binary.canonicalize()?;
        for entry in fs::read_dir(self.platform_dir())? {
            let entry = entry?;
            if entry.file_type()?.is_dir()
                && !entry.file_name().to_string_lossy().starts_with('.')
                && let Ok((home, _)) = managed_home(&entry.path())
                && let Ok(installed) = Java::inspect(&home)
                && installed.binary.canonicalize()? == binary
            {
                fs::remove_dir_all(entry.path())?;
                return Ok(());
            }
        }
        Err(Error::Invalid("unmanaged Java"))
    }

    /// Reuse a matching installation. Set repair to rebuild even if the release file looks healthy.
    pub async fn install_disco(
        &self,
        installer: &Installer<'_>,
        candidate: &Candidate,
        repair: bool,
    ) -> Result<Java> {
        if !candidate.matches(&Platform::current()) {
            return Err(Error::Incompatible);
        }
        let slot = self.platform_dir().join(candidate.slot());
        if !repair
            && let Ok((home, receipt)) = managed_home(&slot)
            && receipt.build == candidate.id()
            && let Ok(java) = Java::inspect(&home)
            && java.version == receipt.version
            && java.major == candidate.major()
            && java.package == candidate.kind()
            && compatible(&java)
            && fingerprint(&slot, installer).await? == receipt.fingerprint
        {
            return Ok(java);
        }
        let stage = self.stage()?;
        let home = installer
            .unpack_disco(candidate, &stage.path().join("files"))
            .await?;
        let java = Java::inspect(&home)?;
        if java.major != candidate.major() || java.package != candidate.kind() || !compatible(&java)
        {
            return Err(Error::Incompatible);
        }
        let hash = fingerprint(stage.path(), installer).await?;
        publish(stage, &slot, java, candidate.id(), installer, hash)
    }

    /// Refresh to the catalog build, or reuse the locally installed component offline.
    pub async fn install_mojang(
        &self,
        installer: &Installer<'_>,
        version: &JavaVersion,
        refresh: bool,
    ) -> Result<Java> {
        let name = segment(
            version
                .component
                .as_deref()
                .ok_or(Error::Invalid("Java component"))?,
        )?;
        let slot = self.platform_dir().join(format!("mojang-{name}"));
        if !refresh
            && let Ok((home, receipt)) = managed_home(&slot)
            && let Ok(java) = Java::inspect(&home)
            && java.version == receipt.version
            && java.major >= version.major_version
            && compatible(&java)
            && fingerprint(&slot, installer).await? == receipt.fingerprint
        {
            return Ok(java);
        }
        let stage = self.stage()?;
        let java = installer
            .runtime(
                &stage.path().join("files"),
                Platform::current().runtime_key()?,
                version,
            )
            .await?;
        if !compatible(&java) {
            return Err(Error::Incompatible);
        }
        let hash = fingerprint(stage.path(), installer).await?;
        publish(stage, &slot, java, name, installer, hash)
    }
    fn stage(&self) -> Result<tempfile::TempDir> {
        let dir = self.platform_dir();
        fs::create_dir_all(&dir)?;
        Ok(tempfile::tempdir_in(dir)?)
    }
}

fn compatible(java: &Java) -> bool {
    let p = Platform::current();
    arch(&java.architecture) == arch(p.arch) && (java.os.is_empty() || os(&java.os) == os(p.os))
}

fn managed_home(slot: &Path) -> Result<(PathBuf, Receipt)> {
    let receipt: Receipt = read_json(&slot.join("receipt.json"))?;
    let home = slot.join(&receipt.home).canonicalize()?;
    if !home.starts_with(slot.canonicalize()?) {
        return Err(Error::Invalid("managed Java home"));
    }
    Ok((home, receipt))
}

// Check the complete installed image on explicit reuse. Desktop discovery stays lightweight.
async fn fingerprint(slot: &Path, installer: &Installer<'_>) -> Result<String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let root = slot.join("files");
    let cancel = installer.cancel.clone();
    tokio::task::spawn_blocking(move || {
        let mut paths = vec![root.clone()];
        let mut hash = Sha256::new();
        let mut buf = vec![0; 65536];
        while let Some(path) = paths.pop() {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let meta = fs::symlink_metadata(&path)?;
            if meta.is_dir() {
                let start = paths.len();
                for entry in fs::read_dir(path)? {
                    paths.push(entry?.path())
                }
                paths[start..].sort();
                continue;
            }
            let name = path
                .strip_prefix(&root)
                .map_err(|_| Error::Invalid("Java file"))?
                .as_os_str()
                .as_encoded_bytes();
            hash.update((name.len() as u64).to_le_bytes());
            hash.update(name);
            if meta.is_symlink() {
                hash.update([1]);
                hash.update(Sha256::digest(
                    fs::read_link(&path)?.as_os_str().as_encoded_bytes(),
                ));
            } else if meta.is_file() {
                hash.update([0]);
                hash.update(meta.len().to_le_bytes());
                let mut file = fs::File::open(path)?;
                loop {
                    if cancel.is_cancelled() {
                        return Err(Error::Cancelled);
                    }
                    let n = file.read(&mut buf)?;
                    if n == 0 {
                        break;
                    }
                    hash.update(&buf[..n]);
                }
            } else {
                return Err(Error::Invalid("Java runtime file"));
            }
        }
        Ok(hex::encode(hash.finalize()))
    })
    .await?
}

fn publish(
    stage: tempfile::TempDir,
    slot: &Path,
    mut java: Java,
    build: &str,
    installer: &Installer<'_>,
    fingerprint: String,
) -> Result<Java> {
    let root = stage.path();
    let binary = java
        .binary
        .strip_prefix(root)
        .map_err(|_| Error::Invalid("Java binary"))?;
    let home = binary
        .parent()
        .and_then(Path::parent)
        .ok_or(Error::Invalid("Java home"))?;
    let receipt = Receipt {
        home: home.into(),
        build: build.into(),
        version: java.version.clone(),
        fingerprint,
    };
    fs::write(root.join("receipt.json"), serde_json::to_vec(&receipt)?)?;
    java.binary = slot.join(binary);
    let backup = tempfile::tempdir_in(slot.parent().ok_or(Error::Invalid("Java slot"))?)?;
    let old = backup.path().join("old");
    if installer.cancel.is_cancelled() {
        return Err(Error::Cancelled);
    }
    let replace = slot.try_exists()?;
    if replace {
        if !slot.join("receipt.json").is_file() {
            return Err(Error::Conflict(vec![slot.into()]));
        }
        fs::rename(slot, &old)?;
    }
    if let Err(err) = fs::rename(root, slot) {
        if replace && fs::rename(&old, slot).is_err() {
            return Err(Error::Conflict(vec![
                slot.into(),
                backup.keep().join("old"),
            ]));
        }
        return Err(err.into());
    }
    Ok(java)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CancellationToken, download::Downloader, java::tests::fake_home};
    #[tokio::test]
    async fn detects_same_length_corruption_without_overwriting_cache() -> Result<()> {
        let root = tempfile::tempdir()?;
        let repo = JavaRepository::new(root.path().into());
        let cancel = CancellationToken::new();
        let network = Downloader::local_only();
        let installer = Installer {
            root: root.path(),
            network: &network,
            cancel: &cancel,
        };
        let stage = repo.stage()?;
        let home = stage.path().join("files");
        fake_home(&home)?;
        fs::write(home.join("modules"), "first")?;
        let java = Java::inspect(&home)?;
        let slot = repo.platform_dir().join("mojang-test");
        let hash = fingerprint(stage.path(), &installer).await?;
        publish(stage, &slot, java, "test", &installer, hash)?;
        let version = JavaVersion {
            component: Some("test".into()),
            major_version: 21,
        };
        repo.install_mojang(&installer, &version, false).await?;
        let file = slot.join("files/modules");
        fs::write(&file, "other")?;
        assert!(
            repo.install_mojang(&installer, &version, false)
                .await
                .is_err()
        );
        assert_eq!(fs::read(file)?, b"other");
        Ok(())
    }
    #[test]
    fn cancelled_replacement_keeps_previous_build() -> Result<()> {
        let root = tempfile::tempdir()?;
        let repo = JavaRepository::new(root.path().into());
        let slot = repo.platform_dir().join("test");
        let cancel = CancellationToken::new();
        let network = Downloader::local_only();
        let installer = Installer {
            root: root.path(),
            network: &network,
            cancel: &cancel,
        };
        let install = |build: &str| {
            let stage = repo.stage()?;
            let home = stage.path().join("files");
            fake_home(&home)?;
            let java = Java::inspect(&home)?;
            publish(stage, &slot, java, build, &installer, String::new())
        };
        install("one")?;
        let java = install("two")?;
        cancel.cancel();
        assert!(matches!(install("three"), Err(Error::Cancelled)));
        assert_eq!(managed_home(&slot)?.1.build, "two");
        assert!(java.binary.is_file());
        repo.uninstall(&java)?;
        assert!(!slot.exists());
        Ok(())
    }
}
