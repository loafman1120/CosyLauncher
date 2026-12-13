use crate::{Error, Result, addon::CurseForge, archive, download::Transfer, install::Installer};
use serde_json::Value;
use std::{fs::File, io::Read, path::Path};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Format {
    CurseForge,
    MultiMC,
    Mcbbs,
    Server,
}
pub struct Pack {
    pub format: Format,
    pub manifest: Value,
    prefix: String,
}
impl Pack {
    pub fn read(path: &Path) -> Result<Self> {
        let mut zip = zip::ZipArchive::new(File::open(path)?)?;
        for (file, format) in [
            ("mmc-pack.json", Format::MultiMC),
            ("mcbbs.packmeta", Format::Mcbbs),
            ("server-manifest.json", Format::Server),
            ("manifest.json", Format::CurseForge),
        ] {
            let Some(name) = zip
                .file_names()
                .find(|v| *v == file || v.ends_with(&format!("/{file}")))
                .map(str::to_owned)
            else {
                continue;
            };
            let prefix = name[..name.len() - file.len()].to_owned();
            let manifest: Value =
                serde_json::from_reader(zip.by_name(&name)?.take(16 * 1024 * 1024))?;
            let format = if format == Format::CurseForge
                && manifest["manifestType"] == "minecraftModpack"
                && manifest.get("addons").is_some()
            {
                Format::Mcbbs
            } else {
                format
            };
            let valid = match format {
                Format::MultiMC => manifest["components"].is_array(),
                Format::Mcbbs | Format::Server => manifest["addons"].is_array(),
                Format::CurseForge => {
                    manifest["manifestType"] == "minecraftModpack"
                        && manifest["manifestVersion"] == 1
                        && manifest["files"].is_array()
                }
            };
            if !valid {
                return Err(Error::Invalid("pack manifest"));
            }
            return Ok(Self {
                format,
                manifest,
                prefix,
            });
        }
        Err(Error::Invalid("unknown pack format"))
    }
}
impl Installer<'_> {
    /// Import game files into a fresh directory. Loader installation remains separate.
    pub async fn import_pack(
        &self,
        path: &Path,
        dest: &Path,
        curse: Option<&CurseForge>,
        optional: bool,
        max_bytes: u64,
    ) -> Result<Pack> {
        if tokio::fs::try_exists(dest).await? {
            return Err(Error::Conflict(vec![dest.into()]));
        }
        let parent = dest.parent().ok_or(Error::Invalid("pack directory"))?;
        tokio::fs::create_dir_all(parent).await?;
        let src = path.to_owned();
        let cancel = self.cancel.clone();
        let stage = tempfile::tempdir_in(parent)?;
        let (stage, pack, mut budget) = tokio::task::spawn_blocking(move || -> Result<_> {
            let pack = Pack::read(&src)?;
            let folders = match pack.format {
                Format::MultiMC => vec![".minecraft", "minecraft"],
                _ => vec![pack.manifest["overrides"].as_str().unwrap_or("overrides")],
            };
            let mut budget = max_bytes;
            for folder in folders {
                let prefix = format!("{}{}/", pack.prefix, folder.trim_end_matches('/'));
                archive::extract(
                    &src,
                    stage.path(),
                    |name| name.strip_prefix(&prefix).map(str::to_owned),
                    &mut budget,
                    &cancel,
                )?;
            }
            Ok((stage, pack, budget))
        })
        .await??;
        let mut jobs = Vec::new();
        if let Some(files) = pack.manifest["files"].as_array() {
            for item in files {
                if self.cancel.is_cancelled() {
                    return Err(Error::Cancelled);
                }
                if item["required"] == false && !optional {
                    continue;
                }
                if let (Some(project), Some(file)) =
                    (item["projectID"].as_u64(), item["fileID"].as_u64())
                    && project > 0
                    && file > 0
                {
                    let api = curse.ok_or(Error::Invalid("CurseForge API key required"))?;
                    let mods = stage.path().join("mods");
                    let job = tokio::select! {_=self.cancel.cancelled()=>return Err(Error::Cancelled),j=api.file(project,file,&mods)=>j?};
                    budget = budget
                        .checked_sub(job.size.ok_or(Error::Invalid("CurseForge file size"))?)
                        .ok_or(Error::Invalid("pack size"))?;
                    jobs.push(job);
                    continue;
                }
                let name = item["path"]
                    .as_str()
                    .ok_or(Error::Invalid("pack file path"))?;
                let path = stage.path().join(archive::relative(name)?);
                let hash = item["hash"]
                    .as_str()
                    .ok_or(Error::Invalid("pack checksum"))?;
                let size = tokio::fs::metadata(&path).await?.len();
                let (sha1, sha512) = match hash.len() {
                    40 => (Some(hash.to_owned()), None),
                    128 => (None, Some(hash.to_owned())),
                    64 => {
                        use sha2::{Digest, Sha256};
                        use tokio::io::AsyncReadExt;
                        let mut file = tokio::fs::File::open(&path).await?;
                        let mut state = Sha256::new();
                        let mut buf = vec![0; 65536];
                        loop {
                            if self.cancel.is_cancelled() {
                                return Err(Error::Cancelled);
                            }
                            let n = file.read(&mut buf).await?;
                            if n == 0 {
                                break;
                            }
                            state.update(&buf[..n]);
                        }
                        if !hex::encode(state.finalize()).eq_ignore_ascii_case(hash) {
                            return Err(Error::Integrity(path));
                        }
                        continue;
                    }
                    _ => return Err(Error::Invalid("pack checksum")),
                };
                jobs.push(Transfer {
                    path,
                    urls: Vec::new(),
                    size: Some(size),
                    sha1,
                    sha512,
                })
            }
        }
        self.network.batch(jobs, self.cancel).await?;
        if self.cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        tokio::fs::rename(stage.path(), dest).await?;
        Ok(pack)
    }
}
