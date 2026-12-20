//! Community catalogs. Only the CurseForge API client receives the project key.
use super::CurseForge;
use crate::{
    CancellationToken, Error, Result,
    download::{Downloader, Transfer},
    segment,
};
use serde::{Deserialize, de::DeserializeOwned};
use std::path::Path;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Mod,
    Pack,
    Data,
    Resource,
    Shader,
}

impl Kind {
    fn class(self) -> (&'static str, &'static str) {
        match self {
            Self::Mod => ("6", "mc-mods"),
            Self::Pack => ("4471", "modpacks"),
            Self::Data => ("6945", "data-packs"),
            Self::Resource => ("12", "texture-packs"),
            Self::Shader => ("6552", "shaders"),
        }
    }
    pub fn folder(self) -> &'static str {
        match self {
            Self::Mod => "mods",
            Self::Resource => "resourcepacks",
            Self::Shader => "shaderpacks",
            Self::Pack | Self::Data => "downloads",
        }
    }
    fn facets(self) -> (&'static str, &'static str) {
        match self {
            Self::Mod => ("mod", ""),
            Self::Pack => ("modpack", ""),
            Self::Data => ("datapack", "datapack"),
            Self::Resource => ("resourcepack", ""),
            Self::Shader => ("shader", ""),
        }
    }
    pub fn accepts(self, name: &str) -> bool {
        let ext = Path::new(name)
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        match self {
            Self::Mod => ext == "jar",
            Self::Pack => matches!(ext.as_str(), "mrpack" | "zip"),
            _ => ext == "zip",
        }
    }
}

pub struct Project {
    pub id: String,
    pub title: String,
    pub description: String,
    pub downloads: u64,
    pub website: String,
    /// Optional project artwork supplied by the catalog service.
    pub image: Option<String>,
    pub categories: Vec<String>,
    pub versions: Vec<String>,
    pub modified: Option<String>,
    pub allowed: bool,
}
pub struct Page<T> {
    pub items: Vec<T>,
    pub next: Option<u32>,
}
pub struct File {
    pub name: String,
    pub info: String,
    pub transfer: Option<Transfer>,
}
pub enum Service {
    Modrinth(Downloader),
    CurseForge(CurseForge),
}

impl Service {
    pub async fn search(
        &self,
        kind: Kind,
        query: &str,
        category: &str,
        game: &str,
        offset: u32,
        cancel: &CancellationToken,
    ) -> Result<Page<Project>> {
        match self {
            Self::Modrinth(http) => {
                let (ty, _) = kind.facets();
                let results = http
                    .search(query, ty, game, category, offset, cancel)
                    .await?;
                let end = offset.saturating_add(results.hits.len() as u32);
                let items = results
                    .hits
                    .into_iter()
                    .map(|p| Project {
                        website: format!("https://modrinth.com/project/{}", p.project_id),
                        id: p.project_id,
                        title: p.title,
                        description: p.description,
                        downloads: p.downloads,
                        allowed: true,
                        image: p.icon_url,
                        categories: p.categories,
                        versions: p.versions,
                        modified: p.date_modified,
                    })
                    .collect();
                Ok(Page {
                    items,
                    next: (end > offset && u64::from(end) < results.total_hits).then_some(end),
                })
            }
            Self::CurseForge(cf) => {
                let (class, slug) = kind.class();
                let mut params = vec![
                    ("gameId", "432"),
                    ("classId", class),
                    ("sortField", "2"),
                    ("sortOrder", "desc"),
                ];
                if !category.is_empty() {
                    params.push(("categoryId", category));
                }
                if !game.is_empty() {
                    params.push(("gameVersion", game));
                }
                if !query.is_empty() {
                    params.push(("searchFilter", query));
                }
                let page = cf
                    .page::<CurseProject>("search", params, offset, cancel)
                    .await?;
                Ok(Page {
                    next: page.next,
                    items: page
                        .items
                        .into_iter()
                        .map(|p| Project {
                            website: format!(
                                "https://www.curseforge.com/minecraft/{slug}/{}",
                                p.slug
                            ),
                            id: p.id.to_string(),
                            title: p.name,
                            description: p.summary,
                            downloads: p.download_count as u64,
                            allowed: p.allow_mod_distribution != Some(false),
                            image: p.logo.and_then(CurseLogo::artwork),
                            categories: p
                                .categories
                                .into_iter()
                                .map(|c| c.id.to_string())
                                .collect(),
                            versions: p
                                .latest_files_indexes
                                .into_iter()
                                .filter_map(|v| v.game_version)
                                .collect(),
                            modified: p.date_modified,
                        })
                        .collect(),
                })
            }
        }
    }

    pub async fn files(
        &self,
        kind: Kind,
        id: &str,
        game: &str,
        offset: u32,
        cancel: &CancellationToken,
    ) -> Result<Page<File>> {
        let dir = Path::new("");
        let mut items = vec![];
        let mut next = None;
        match self {
            Self::Modrinth(http) => {
                let versions = http.versions(id, game, kind.facets().1, cancel).await?;
                for v in versions {
                    let info = format!(
                        "{} · {} · {}",
                        v.version_number,
                        v.loaders.join(", "),
                        v.game_versions.join(", ")
                    );
                    for f in v.files {
                        if kind.accepts(&f.filename) {
                            items.push(File {
                                transfer: f.transfer(dir).ok(),
                                name: f.filename,
                                info: info.clone(),
                            });
                        }
                    }
                }
            }
            Self::CurseForge(cf) => {
                let id = id
                    .parse::<u64>()
                    .map_err(|_| Error::Invalid("project id"))?;
                let mut params = vec![];
                if !game.is_empty() {
                    params.push(("gameVersion", game));
                }
                let page = cf
                    .page::<CurseFile>(&format!("{id}/files"), params, offset, cancel)
                    .await?;
                next = page.next;
                for f in page.items {
                    if kind.accepts(&f.file_name) && !f.is_server_pack.unwrap_or(false) {
                        items.push(File {
                            transfer: f.transfer(dir).ok(),
                            name: f.file_name,
                            info: f.game_versions.join(", "),
                        });
                    }
                }
            }
        }
        Ok(Page { items, next })
    }
}

#[derive(Deserialize)]
pub(super) struct Response<T> {
    pub(super) data: T,
    pagination: Option<Pagination>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Pagination {
    total_count: u32,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CurseProject {
    id: u64,
    name: String,
    summary: String,
    slug: String,
    download_count: f64,
    allow_mod_distribution: Option<bool>,
    logo: Option<CurseLogo>,
    date_modified: Option<String>,
    #[serde(default)]
    categories: Vec<CurseCategory>,
    #[serde(default)]
    latest_files_indexes: Vec<CurseVersion>,
}
#[derive(Deserialize)]
struct CurseCategory {
    id: u64,
}
#[derive(Deserialize)]
struct CurseVersion {
    #[serde(rename = "gameVersion")]
    game_version: Option<String>,
}
#[derive(Deserialize)]
struct CurseLogo {
    url: Option<String>,
    #[serde(rename = "thumbnailUrl")]
    thumbnail: Option<String>,
}
impl CurseLogo {
    fn artwork(self) -> Option<String> {
        self.thumbnail
            .filter(|url| !url.trim().is_empty())
            .or(self.url)
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CurseFile {
    file_name: String,
    download_url: Option<String>,
    file_length: u64,
    hashes: Vec<Hash>,
    #[serde(default)]
    game_versions: Vec<String>,
    is_available: Option<bool>,
    is_server_pack: Option<bool>,
}
#[derive(Deserialize)]
struct Hash {
    algo: u8,
    value: String,
}
impl CurseFile {
    pub(super) fn transfer(&self, dir: &Path) -> Result<Transfer> {
        let url = self
            .download_url
            .as_deref()
            .filter(|url| url.starts_with("https://") && self.is_available != Some(false))
            .ok_or(Error::Invalid("CurseForge distribution unavailable"))?;
        Ok(Transfer {
            path: dir.join(segment(&self.file_name)?),
            urls: vec![url.to_owned()],
            size: Some(self.file_length),
            sha1: self
                .hashes
                .iter()
                .find(|h| h.algo == 1)
                .map(|h| h.value.clone()),
            sha512: None,
        })
    }
}
impl CurseForge {
    pub(super) async fn request<T: DeserializeOwned>(
        &self,
        path: &str,
        params: &[(&str, &str)],
    ) -> Result<T> {
        let mut response = self
            .http
            .get(format!("https://api.curseforge.com/v1/mods/{path}"))
            .header("x-api-key", self.key.clone())
            .query(params)
            .send()
            .await?
            .error_for_status()?;
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            if bytes.len() + chunk.len() > 32 * 1024 * 1024 {
                return Err(Error::Invalid("metadata size"));
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(serde_json::from_slice(&bytes)?)
    }
    async fn page<T: DeserializeOwned>(
        &self,
        path: &str,
        params: Vec<(&str, &str)>,
        offset: u32,
        cancel: &CancellationToken,
    ) -> Result<Page<T>> {
        let index = offset.to_string();
        let mut query = params;
        query.push(("index", &index));
        query.push(("pageSize", "20"));
        let response: Response<Vec<T>> = tokio::select! {
            _=cancel.cancelled()=>return Err(Error::Cancelled),
            r=self.request(path,&query)=>r?,
        };
        let end = offset.saturating_add(response.data.len() as u32);
        let next = response
            .pagination
            .filter(|p| end > offset && end < p.total_count && end <= 9980)
            .map(|_| end);
        Ok(Page {
            items: response.data,
            next,
        })
    }
}
