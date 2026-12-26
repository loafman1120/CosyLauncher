//! Install official manifests and prepare an existing repository for launch.
use crate::{
    CancellationToken, Error, Result,
    account::Account,
    archive,
    download::{Downloader, Transfer},
    files::AssetIndex,
    launch::{LaunchOptions, LaunchPlan},
    manifest::{Manifest, Platform},
    repository::{Instance, Repository, Resolved},
    segment,
};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    io::Write,
    path::{Path, PathBuf},
};
use tokio::fs;

#[derive(Deserialize)]
pub struct Catalog {
    pub latest: Latest,
    pub versions: Vec<Release>,
}
#[derive(Deserialize)]
pub struct Latest {
    pub release: String,
    pub snapshot: String,
}
#[derive(Clone, Deserialize)]
pub struct Release {
    pub id: String,
    pub url: String,
    pub sha1: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(rename = "releaseTime")]
    pub release_time: String,
}
#[derive(Clone, Copy)]
pub enum Loader {
    Fabric,
    Quilt,
    LegacyFabric,
}
impl Loader {
    fn endpoint(self) -> &'static str {
        match self {
            Self::Fabric => "https://meta.fabricmc.net/v2/versions/loader",
            Self::LegacyFabric => "https://meta.legacyfabric.net/v2/versions/loader",
            Self::Quilt => "https://meta.quiltmc.org/v3/versions/loader",
        }
    }
}
#[derive(Deserialize)]
pub struct LoaderEntry {
    pub loader: LoaderVersion,
}
#[derive(Clone, Deserialize)]
pub struct LoaderVersion {
    pub version: String,
    pub stable: Option<bool>,
}
pub struct LiteLoader<'a> {
    pub version: &'a str,
    pub url: &'a str,
    pub libraries: Vec<serde_json::Value>,
}

pub struct Installer<'a> {
    pub root: &'a Path,
    pub network: &'a Downloader,
    pub cancel: &'a CancellationToken,
}
impl Installer<'_> {
    pub async fn liteloader(
        &self,
        id: &str,
        game: &str,
        mut loader: LiteLoader<'_>,
        platform: &Platform<'_>,
    ) -> Result<()> {
        loader.libraries.push(serde_json::json!({
            "name":format!("com.mumfrey:liteloader:{}",segment(loader.version)?),
            "downloads":{"artifact":{"url":loader.url}}
        }));
        let data = serde_json::json!({
            "id":segment(id)?,"inheritsFrom":segment(game)?,
            "mainClass":"net.minecraft.launchwrapper.Launch",
            "arguments":{"game":["--tweakClass","com.mumfrey.liteloader.launch.LiteLoaderTweaker"]},
            "libraries":loader.libraries,"logging":{}
        });
        self.install_manifest(id, &serde_json::to_vec(&data)?, platform)
            .await
    }
    pub async fn catalog(&self) -> Result<Catalog> {
        self.network
            .metadata(
                "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json",
                self.cancel,
            )
            .await
    }
    pub async fn loaders(&self, loader: Loader, game: &str) -> Result<Vec<LoaderEntry>> {
        self.network
            .metadata(
                &format!("{}/{}", loader.endpoint(), segment(game)?),
                self.cancel,
            )
            .await
    }
    pub async fn vanilla(&self, release: &Release, platform: &Platform<'_>) -> Result<()> {
        let stage = tempfile::tempdir()?;
        let path = stage.path().join("manifest.json");
        self.network
            .fetch(
                &Transfer {
                    path: path.clone(),
                    urls: vec![release.url.clone()],
                    size: None,
                    sha1: Some(release.sha1.clone()),
                    sha512: None,
                },
                self.cancel,
            )
            .await?;
        let bytes = fs::read(path).await?;
        self.install_manifest(&release.id, &bytes, platform).await
    }
    /// Requires the parent version to have been installed first.
    pub async fn loader(
        &self,
        id: &str,
        game: &str,
        loader: Loader,
        version: &str,
        platform: &Platform<'_>,
    ) -> Result<()> {
        let url = format!(
            "{}/{}/{}/profile/json",
            loader.endpoint(),
            segment(game)?,
            segment(version)?
        );
        let mut data: serde_json::Value = self.network.metadata(&url, self.cancel).await?;
        if data["inheritsFrom"] != game {
            return Err(Error::Invalid("loader parent"));
        }
        data["id"] = id.into();
        self.install_manifest(id, &serde_json::to_vec(&data)?, platform)
            .await
    }
    /// Accept only trusted manifests. The version JSON becomes visible after dependencies are ready.
    pub async fn install_manifest(
        &self,
        id: &str,
        bytes: &[u8],
        platform: &Platform<'_>,
    ) -> Result<()> {
        let manifest = Manifest::parse(bytes)?;
        if manifest.id.as_deref() != Some(segment(id)?) || !manifest.is_instance() {
            return Err(Error::Invalid("installation manifest"));
        }
        let dir = self.root.join("versions").join(id);
        let path = dir.join(format!("{id}.json"));
        let root = self.root.to_owned();
        let cancel = self.cancel.clone();
        let mut repo =
            tokio::task::spawn_blocking(move || Repository::scan(&root, || cancel.is_cancelled()))
                .await??;
        if repo.instances.contains_key(id)
            || fs::try_exists(&path).await?
            || repo
                .diagnostics
                .iter()
                .any(|(file, _)| file.starts_with(&dir))
        {
            return Err(Error::Conflict(vec![path]));
        }
        repo.instances.insert(
            id.into(),
            Instance {
                path: path.clone(),
                manifest,
            },
        );
        self.repair(&repo.resolve(id)?, platform, None).await?;
        fs::create_dir_all(&dir).await?;
        let mut temp = tempfile::NamedTempFile::new_in(&dir)?;
        temp.write_all(bytes)?;
        temp.as_file().sync_all()?;
        if self.cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        temp.persist_noclobber(path).map_err(|e| e.error)?;
        Ok(())
    }

    pub async fn repair(
        &self,
        game: &Resolved<'_>,
        platform: &Platform<'_>,
        run: Option<&Path>,
    ) -> Result<Option<PathBuf>> {
        if !platform.allows_iter(game.layers.iter().flat_map(|m| &m.compatibility_rules))? {
            return Err(Error::Incompatible);
        }
        let index = game.asset_index(self.root)?;
        let mut jobs = vec![
            Transfer::from(&game.client(self.root)?),
            Transfer::from(&index),
        ];
        if let Some((file, _)) = game.logging(self.root)? {
            jobs.push(Transfer::from(&file));
        }
        jobs.extend(
            game.dependencies(self.root, platform)?
                .iter()
                .map(|d| Transfer::from(&d.file)),
        );
        self.network.batch(jobs, self.cancel).await?;
        let assets: AssetIndex = serde_json::from_slice(&fs::read(index.path).await?)?;
        let objects = assets.files(self.root)?;
        self.network
            .batch(objects.iter().map(Transfer::from).collect(), self.cancel)
            .await?;
        let virtual_dir = self.root.join("assets/virtual").join(game.index_name());
        if assets.virtual_assets || assets.map_to_resources {
            for (name, asset) in &assets.objects {
                let rel = archive::relative(name)?;
                let src = self
                    .root
                    .join("assets/objects")
                    .join(&asset.hash[..2])
                    .join(&asset.hash);
                let mut dirs = Vec::new();
                if assets.virtual_assets {
                    dirs.push(virtual_dir.clone())
                }
                if assets.map_to_resources
                    && let Some(run) = run
                {
                    dirs.push(run.join("resources"))
                }
                for dir in dirs {
                    if self.cancel.is_cancelled() {
                        return Err(Error::Cancelled);
                    }
                    let dest = dir.join(rel);
                    let parent = dest.parent().ok_or(Error::Invalid("asset parent"))?;
                    fs::create_dir_all(parent).await?;
                    let temp = tempfile::NamedTempFile::new_in(parent)?;
                    fs::copy(&src, temp.path()).await?;
                    temp.persist(dest).map_err(|e| e.error)?;
                }
            }
        }
        Ok(assets.virtual_assets.then_some(virtual_dir))
    }

    pub async fn prepare(
        &self,
        game: &Resolved<'_>,
        account: &Account,
        java: &Path,
        run: &Path,
        platform: Platform<'_>,
        mut parameters: BTreeMap<String, String>,
    ) -> Result<Prepared> {
        let legacy = self.repair(game, &platform, Some(run)).await?;
        fs::create_dir_all(run).await?;
        let archives = game
            .dependencies(self.root, &platform)?
            .into_iter()
            .filter(|d| d.native)
            .map(|d| (d.file.path, d.exclude.to_owned()))
            .collect();
        let natives = archive::natives(archives, self.cancel.clone()).await?;
        if let Some(path) = legacy {
            parameters.insert(
                "game_assets".into(),
                std::path::absolute(path)?.to_string_lossy().into_owned(),
            );
        }
        parameters.extend(account.parameters()?);
        parameters.remove("auth_session");
        let mut plan = game.launch_plan(LaunchOptions {
            root: self.root,
            java,
            directory: run,
            natives: natives.path(),
            platform,
            parameters,
            jvm_args: Vec::new(),
            game_args: Vec::new(),
            environment: BTreeMap::new(),
        })?;
        if self.cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        if let Some(agent) = &account.agent {
            plan.args.insert(0, agent.clone());
        }
        Ok(Prepared { plan, natives })
    }
}

pub struct Prepared {
    pub plan: LaunchPlan,
    natives: tempfile::TempDir,
}
impl Prepared {
    pub fn spawn(self) -> Result<Running> {
        Ok(Running {
            child: self.plan.spawn()?,
            _natives: self.natives,
        })
    }
}
/// Retain until the game exits so its native libraries remain available.
pub struct Running {
    pub child: tokio::process::Child,
    _natives: tempfile::TempDir,
}
