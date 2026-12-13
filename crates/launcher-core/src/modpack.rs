//! Modrinth client pack import. Publish only a complete, new game directory.
use crate::{Error, Result, archive, download::Transfer, install::Installer};
use serde::Deserialize;
use std::{collections::BTreeMap, fs::File, io::Read, path::Path};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Modrinth {
    pub name: String,
    pub version_id: String,
    pub dependencies: BTreeMap<String, String>,
    game: String,
    format_version: u32,
    files: Vec<PackFile>,
}
#[derive(Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackFile {
    pub path: String,
    pub hashes: BTreeMap<String, String>,
    pub downloads: Vec<String>,
    pub file_size: u64,
    pub env: Option<BTreeMap<String, String>>,
}
impl Modrinth {
    pub fn read(path: &Path) -> Result<Self> {
        let mut zip = zip::ZipArchive::new(File::open(path)?)?;
        let entry = zip.by_name("modrinth.index.json")?;
        let pack: Self = serde_json::from_reader(entry.take(16 * 1024 * 1024))?;
        if pack.game != "minecraft"
            || pack.format_version != 1
            || !pack.dependencies.contains_key("minecraft")
        {
            return Err(Error::Invalid("Modrinth index"));
        }
        Ok(pack)
    }
}
impl Installer<'_> {
    /// Returns the pack metadata, including loader and game requirements.
    pub async fn modrinth(
        &self,
        path: &Path,
        dest: &Path,
        optional: bool,
        max_bytes: u64,
    ) -> Result<Modrinth> {
        let source = path.to_owned();
        let pack = tokio::task::spawn_blocking(move || Modrinth::read(&source)).await??;
        if tokio::fs::try_exists(dest).await? {
            return Err(Error::Conflict(vec![dest.into()]));
        }
        let parent = dest.parent().ok_or(Error::Invalid("pack directory"))?;
        tokio::fs::create_dir_all(parent).await?;
        let stage = tempfile::tempdir_in(parent)?;
        let mut jobs = Vec::new();
        let mut budget = max_bytes;
        for file in &pack.files {
            if let Some(env) = &file.env {
                match env.get("client").map(String::as_str) {
                    Some("unsupported") => continue,
                    Some("optional") if !optional => continue,
                    Some("required" | "optional") => {}
                    _ => return Err(Error::Invalid("Modrinth environment")),
                }
            }
            let sha512 = file
                .hashes
                .get("sha512")
                .filter(|v| v.len() == 128 && v.bytes().all(|b| b.is_ascii_hexdigit()))
                .ok_or(Error::Invalid("Modrinth SHA-512"))?;
            budget = budget
                .checked_sub(file.file_size)
                .ok_or(Error::Invalid("pack size"))?;
            jobs.push(Transfer {
                path: stage.path().join(archive::relative(&file.path)?),
                urls: file.downloads.clone(),
                sha1: file.hashes.get("sha1").cloned(),
                sha512: Some(sha512.clone()),
                size: Some(file.file_size),
            });
        }
        self.network.batch(jobs, self.cancel).await?;
        let source = path.to_owned();
        let cancel = self.cancel.clone();
        let stage = tokio::task::spawn_blocking(move || -> Result<_> {
            for prefix in ["overrides/", "client-overrides/"] {
                archive::extract(
                    &source,
                    stage.path(),
                    |name| name.strip_prefix(prefix).map(str::to_owned),
                    &mut budget,
                    &cancel,
                )?;
            }
            Ok(stage)
        })
        .await??;
        if self.cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        tokio::fs::rename(stage.path(), dest).await?;
        Ok(pack)
    }
}
pub mod import;

pub mod components;
pub mod export;
