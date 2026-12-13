//! Local mod metadata and remote project catalogs.
use crate::{
    CancellationToken, Error, Result,
    download::{Downloader, Transfer},
    segment,
};
use reqwest::{Client, Url, header::HeaderValue};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    time::Duration,
};

pub struct ModInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub loader: &'static str,
}
pub fn inspect(path: &Path) -> Result<Vec<ModInfo>> {
    let mut jar = zip::ZipArchive::new(File::open(path)?)?;
    let mut mods = Vec::new();
    for (file, loader) in [
        ("fabric.mod.json", "fabric"),
        ("quilt.mod.json", "quilt"),
        ("META-INF/neoforge.mods.toml", "neoforge"),
        ("META-INF/mods.toml", "forge"),
        ("mcmod.info", "forge"),
    ] {
        let mut text = String::new();
        match jar.by_name(file) {
            Ok(entry) => entry.take(2 * 1024 * 1024).read_to_string(&mut text)?,
            Err(zip::result::ZipError::FileNotFound) => continue,
            Err(e) => return Err(e.into()),
        };
        let data: Value = if file.ends_with(".toml") {
            toml::from_str(&text).map_err(|_| Error::Invalid("mods.toml"))?
        } else {
            serde_json::from_str(&text)?
        };
        let entries = match file {
            "quilt.mod.json" => std::slice::from_ref(&data["quilt_loader"]),
            "fabric.mod.json" => std::slice::from_ref(&data),
            "mcmod.info" => data
                .as_array()
                .or_else(|| data["modList"].as_array())
                .map(Vec::as_slice)
                .unwrap_or_default(),
            _ => data["mods"]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default(),
        };
        for item in entries {
            let Some(id) = ["id", "modId", "modid"]
                .iter()
                .find_map(|k| item[k].as_str())
            else {
                continue;
            };
            let name = ["/name", "/displayName", "/metadata/name"]
                .iter()
                .find_map(|k| item.pointer(k).and_then(Value::as_str))
                .unwrap_or(id);
            mods.push(ModInfo {
                id: id.into(),
                name: name.into(),
                version: item["version"].as_str().unwrap_or_default().into(),
                loader,
            });
        }
    }
    Ok(mods)
}
pub fn set_enabled(path: &Path, enabled: bool) -> Result<PathBuf> {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or(Error::Invalid("mod name"))?;
    let stem = name.strip_suffix(".disabled").unwrap_or(name);
    if !stem.ends_with(".jar") && !stem.ends_with(".zip") {
        return Err(Error::Invalid("mod extension"));
    }
    let dest = if enabled {
        path.with_file_name(stem)
    } else {
        path.with_file_name(format!("{stem}.disabled"))
    };
    if path != dest {
        if dest.try_exists()? {
            return Err(Error::Conflict(vec![dest]));
        }
        std::fs::rename(path, &dest)?;
    }
    Ok(dest)
}

#[derive(Deserialize)]
pub struct Results {
    pub hits: Vec<Project>,
    pub total_hits: u64,
}
#[derive(Deserialize)]
pub struct Project {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub downloads: u64,
}
#[derive(Deserialize)]
pub struct Version {
    pub id: String,
    pub version_number: String,
    pub files: Vec<RemoteFile>,
    pub dependencies: Vec<Dependency>,
}
#[derive(Deserialize)]
pub struct Dependency {
    pub version_id: Option<String>,
    pub project_id: Option<String>,
    pub dependency_type: String,
}
#[derive(Deserialize)]
pub struct RemoteFile {
    pub primary: bool,
    pub filename: String,
    pub url: String,
    pub size: u64,
    pub hashes: Hashes,
}
#[derive(Deserialize)]
pub struct Hashes {
    pub sha1: String,
    pub sha512: String,
}
impl RemoteFile {
    pub fn transfer(&self, dir: &Path) -> Result<Transfer> {
        Ok(Transfer {
            path: dir.join(segment(&self.filename)?),
            urls: vec![self.url.clone()],
            size: Some(self.size),
            sha1: Some(self.hashes.sha1.clone()),
            sha512: Some(self.hashes.sha512.clone()),
        })
    }
}
impl Downloader {
    pub async fn search(
        &self,
        query: &str,
        kind: &str,
        game: &str,
        loader: &str,
        offset: u32,
        cancel: &CancellationToken,
    ) -> Result<Results> {
        let mut url = Url::parse("https://api.modrinth.com/v2/search")
            .map_err(|_| Error::Invalid("search URL"))?;
        let mut facets = vec![vec![format!("project_type:{kind}")]];
        if !game.is_empty() {
            facets.push(vec![format!("versions:{game}")])
        }
        if !loader.is_empty() {
            facets.push(vec![format!("categories:{loader}")])
        }
        url.query_pairs_mut()
            .append_pair("query", query)
            .append_pair("facets", &json!(facets).to_string())
            .append_pair("offset", &offset.to_string());
        self.metadata(url.as_str(), cancel).await
    }
    pub async fn versions(
        &self,
        project: &str,
        game: &str,
        loader: &str,
        cancel: &CancellationToken,
    ) -> Result<Vec<Version>> {
        let mut url = Url::parse("https://api.modrinth.com/v2/")
            .map_err(|_| Error::Invalid("project URL"))?;
        url.path_segments_mut()
            .map_err(|_| Error::Invalid("project path"))?
            .pop_if_empty()
            .extend(["project", segment(project)?, "version"]);
        if !game.is_empty() {
            url.query_pairs_mut()
                .append_pair("game_versions", &json!([game]).to_string());
        }
        if !loader.is_empty() {
            url.query_pairs_mut()
                .append_pair("loaders", &json!([loader]).to_string());
        }
        self.metadata(url.as_str(), cancel).await
    }
}

pub struct CurseForge {
    http: Client,
    key: HeaderValue,
}
impl CurseForge {
    pub fn new(key: &str) -> Result<Self> {
        let mut key =
            HeaderValue::from_str(key).map_err(|_| Error::Invalid("CurseForge API key"))?;
        key.set_sensitive(true);
        Ok(Self {
            http: Client::builder()
                .https_only(true)
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(30))
                .build()?,
            key,
        })
    }
    pub async fn file(&self, project: u64, file: u64, dir: &Path) -> Result<Transfer> {
        let data: Value = self
            .http
            .get(format!(
                "https://api.curseforge.com/v1/mods/{project}/files/{file}"
            ))
            .header("X-API-KEY", self.key.clone())
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let item = &data["data"];
        let name = segment(
            item["fileName"]
                .as_str()
                .ok_or(Error::Invalid("CurseForge filename"))?,
        )?;
        let url = item["downloadUrl"]
            .as_str()
            .ok_or(Error::Invalid("CurseForge distribution unavailable"))?;
        let sha1 = item["hashes"]
            .as_array()
            .and_then(|hashes| hashes.iter().find(|h| h["algo"] == 1))
            .and_then(|h| h["value"].as_str())
            .map(str::to_owned);
        Ok(Transfer {
            path: dir.join(name),
            urls: vec![url.into()],
            size: item["fileLength"].as_u64(),
            sha1,
            sha512: None,
        })
    }
}
