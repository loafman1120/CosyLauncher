//! Trusted Forge installer import. Processors run as ordinary Java programs.
use crate::{
    Error, Result, archive,
    download::Transfer,
    install::Installer,
    manifest::{Manifest, Platform},
    repository::Resolved,
    segment,
};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    io::Read,
    path::{Path, PathBuf},
};
use tokio::fs;

pub enum Distribution {
    Forge,
    NeoForge,
    NeoForgeLegacy,
}
impl Distribution {
    pub fn artifact(&self, version: &str, path: PathBuf, sha1: String) -> Result<Transfer> {
        let (base, name) = match self {
            Self::Forge => (
                "https://maven.minecraftforge.net/net/minecraftforge",
                "forge",
            ),
            Self::NeoForge => (
                "https://maven.neoforged.net/releases/net/neoforged",
                "neoforge",
            ),
            Self::NeoForgeLegacy => (
                "https://maven.neoforged.net/releases/net/neoforged",
                "forge",
            ),
        };
        let version = segment(version)?;
        Ok(Transfer {
            path,
            urls: vec![format!(
                "{base}/{name}/{version}/{name}-{version}-installer.jar"
            )],
            size: None,
            sha1: Some(sha1),
            sha512: None,
        })
    }
}
pub(crate) fn artifact(base: &Path, value: &str) -> Result<PathBuf> {
    let (name, ext) = value.split_once('@').unwrap_or((value, "jar"));
    let parts: Vec<_> = name.split(':').collect();
    let (group, name, ver, suffix) = match parts.as_slice() {
        [g, n, v] => (*g, *n, *v, String::new()),
        [g, n, v, c] => (*g, *n, *v, format!("-{c}")),
        _ => return Err(Error::Invalid("Forge coordinate")),
    };
    let relative = format!(
        "{}/{name}/{ver}/{name}-{ver}{suffix}.{ext}",
        group.replace('.', "/")
    );
    Ok(base.join(archive::relative(&relative)?))
}
type Vars = BTreeMap<String, String>;
fn literal(value: &str, vars: &Vars, libs: &Path) -> Result<String> {
    if let Some(coord) = value.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
        return Ok(artifact(libs, coord)?.to_string_lossy().into_owned());
    }
    let mut s = value.chars();
    let mut out = String::new();
    while let Some(c) = s.next() {
        match c {
            '\\' => out.push(s.next().ok_or(Error::Invalid("processor escape"))?),
            '{' | '\'' => {
                let end = if c == '{' { '}' } else { c };
                let mut key = String::new();
                loop {
                    let ch = s.next().ok_or(Error::Invalid("processor expression"))?;
                    if ch == end {
                        break;
                    }
                    key.push(if ch == '\\' {
                        s.next().ok_or(Error::Invalid("processor escape"))?
                    } else {
                        ch
                    });
                }
                if c == '{' {
                    out.push_str(vars.get(&key).ok_or(Error::Invalid("processor variable"))?)
                } else {
                    out.push_str(&key)
                }
            }
            _ => out.push(c),
        }
    }
    Ok(out)
}
#[derive(Deserialize)]
struct Processor {
    jar: String,
    #[serde(default)]
    classpath: Vec<String>,
    args: Vec<String>,
    sides: Option<Vec<String>>,
    outputs: Option<Vars>,
}
fn main_class(path: &Path) -> Result<String> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path)?)?;
    let mut text = String::new();
    zip.by_name("META-INF/MANIFEST.MF")?
        .take(1024 * 1024)
        .read_to_string(&mut text)?;
    text.replace("\r\n ", "")
        .replace("\n ", "")
        .lines()
        .find_map(|s| s.strip_prefix("Main-Class: "))
        .map(|s| s.trim().to_owned())
        .ok_or(Error::Invalid("processor Main-Class"))
}
fn required<'a>(value: &'a Value, key: &'static str) -> Result<&'a str> {
    value
        .pointer(key)
        .and_then(Value::as_str)
        .ok_or(Error::Invalid(key))
}
pub(crate) async fn copy_library(from: &Path, to: &Path) -> Result<()> {
    let parent = to.parent().ok_or(Error::Invalid("library path"))?;
    fs::create_dir_all(parent).await?;
    let tmp = tempfile::NamedTempFile::new_in(parent)?;
    fs::copy(from, tmp.path()).await?;
    tmp.persist(to).map_err(|e| e.error)?;
    Ok(())
}
impl Installer<'_> {
    /// Only call for an installer from a trusted distribution. Never executes a shell.
    pub async fn forge(
        &self,
        installer: &Path,
        id: &str,
        java: &Path,
        platform: &Platform<'_>,
    ) -> Result<()> {
        let root = std::path::absolute(self.root)?;
        let libs = root.join("libraries");
        let installer = std::path::absolute(installer)?;
        let file = installer.clone();
        let cancel = self.cancel.clone();
        let work = tokio::task::spawn_blocking(move || -> Result<_> {
            let work = tempfile::tempdir()?;
            let mut budget = 1024 * 1024 * 1024;
            archive::extract(
                &file,
                work.path(),
                |s| Some(s.to_owned()),
                &mut budget,
                &cancel,
            )?;
            Ok(work)
        })
        .await??;
        let dir = work.path();
        let profile: Value =
            serde_json::from_slice(&fs::read(dir.join("install_profile.json")).await?)?;
        let mut version: Value = if profile["versionInfo"].is_object() {
            let src = dir.join(archive::relative(required(&profile, "/install/filePath")?)?);
            let dst = artifact(&libs, required(&profile, "/install/path")?)?;
            copy_library(&src, &dst).await?;
            profile["versionInfo"].clone()
        } else {
            let path = required(&profile, "/json")?.trim_start_matches('/');
            serde_json::from_slice(&fs::read(dir.join(archive::relative(path)?)).await?)?
        };
        if !version.is_object() {
            return Err(Error::Invalid("Forge version"));
        }
        let game = segment(
            profile["minecraft"]
                .as_str()
                .or_else(|| version["inheritsFrom"].as_str())
                .or_else(|| profile["install"]["minecraft"].as_str())
                .ok_or(Error::Invalid("Forge parent"))?,
        )?
        .to_owned();
        if version["inheritsFrom"]
            .as_str()
            .is_some_and(|value| value != game)
        {
            return Err(Error::Invalid("Forge game version"));
        }
        version["id"] = segment(id)?.into();
        version["inheritsFrom"] = game.clone().into();
        if fs::try_exists(root.join("versions").join(id)).await? {
            return Err(Error::Conflict(vec![root.join("versions").join(id)]));
        }
        let client = root
            .join("versions")
            .join(&game)
            .join(format!("{game}.jar"));
        let isolated = dir.join("minecraft.jar");
        fs::copy(client, &isolated).await?;
        if let Some(libraries) = profile["libraries"].as_array() {
            let manifest: Manifest =
                serde_json::from_value(serde_json::json!({"libraries":libraries}))?;
            let resolved = Resolved {
                id,
                base: &game,
                jar: &game,
                layers: vec![&manifest],
            };
            let mut jobs = Vec::new();
            for dep in resolved.dependencies(&root, platform)? {
                let rel = dep
                    .file
                    .path
                    .strip_prefix(&libs)
                    .map_err(|_| Error::Invalid("processor library"))?;
                let src = dir.join("maven").join(rel);
                if fs::try_exists(&src).await? {
                    let mut local = Transfer::from(&dep.file);
                    local.path = src.clone();
                    local.urls.clear();
                    self.network.fetch(&local, self.cancel).await?;
                    copy_library(&src, &dep.file.path).await?;
                } else {
                    jobs.push(Transfer::from(&dep.file))
                }
            }
            self.network.batch(jobs, self.cancel).await?;
        }
        if let Some(coord) = profile["path"].as_str() {
            let src = artifact(&dir.join("maven"), coord)?;
            if fs::try_exists(&src).await? {
                copy_library(&src, &artifact(&libs, coord)?).await?;
            }
        }
        let mut vars = Vars::new();
        for (k, path) in [
            ("MINECRAFT_JAR", &isolated),
            ("INSTALLER", &installer),
            ("ROOT", &root),
            ("LIBRARY_DIR", &libs),
        ] {
            vars.insert(k.into(), path.to_string_lossy().into_owned());
        }
        vars.insert("SIDE".into(), "client".into());
        vars.insert("MINECRAFT_VERSION".into(), game);
        if let Some(data) = profile["data"].as_object() {
            for (key, item) in data {
                let Some(raw) = item["client"].as_str() else {
                    continue;
                };
                let value = if raw.starts_with(['[', '\'', '{']) {
                    literal(raw, &vars, &libs)?
                } else {
                    dir.join(archive::relative(raw.trim_start_matches('/'))?)
                        .to_string_lossy()
                        .into_owned()
                };
                vars.insert(key.clone(), value);
            }
        }
        if let Some(items) = profile["processors"].as_array() {
            for item in items {
                let proc: Processor = serde_json::from_value(item.clone())?;
                if proc.sides.is_some_and(|s| !s.iter().any(|v| v == "client")) {
                    continue;
                }
                let jar = artifact(&libs, &proc.jar)?;
                let mut cp = proc
                    .classpath
                    .iter()
                    .map(|s| artifact(&libs, s))
                    .collect::<Result<Vec<_>>>()?;
                cp.push(jar.clone());
                let cp =
                    std::env::join_paths(cp).map_err(|_| Error::Invalid("processor classpath"))?;
                let args = proc
                    .args
                    .iter()
                    .map(|arg| literal(arg, &vars, &libs))
                    .collect::<Result<Vec<_>>>()?;
                let mut cmd = tokio::process::Command::new(java);
                cmd.env_remove("COSY_CURSEFORGE_API_KEY");
                cmd.current_dir(dir)
                    .kill_on_drop(true)
                    .arg("-cp")
                    .arg(cp)
                    .arg(main_class(&jar)?)
                    .args(args);
                let status = tokio::select! {biased;_=self.cancel.cancelled()=>return Err(Error::Cancelled),s=cmd.status()=>s?};
                if !status.success() {
                    return Err(Error::Processor(status.code()));
                }
                for (key, hash) in proc.outputs.unwrap_or_default() {
                    let path = PathBuf::from(literal(&key, &vars, &libs)?);
                    let sha1 = literal(&hash, &vars, &libs)?;
                    self.network
                        .fetch(
                            &Transfer {
                                path,
                                urls: vec![],
                                size: None,
                                sha1: Some(sha1),
                                sha512: None,
                            },
                            self.cancel,
                        )
                        .await?;
                }
            }
        }
        self.install_manifest(id, &serde_json::to_vec(&version)?, platform)
            .await
    }
}
