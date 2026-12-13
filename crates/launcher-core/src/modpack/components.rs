use super::{
    Modrinth,
    import::{Format, Pack},
};
use crate::{
    Error, Result,
    forge::Distribution,
    install::{Installer, Loader},
    manifest::Platform,
    repository::Repository,
    segment,
};
use std::{collections::BTreeMap, path::Path};

pub enum Component {
    Fabric(String),
    Quilt(String),
    Forge(String),
    NeoForge(String),
    LegacyFabric(String),
}
pub struct Requirements {
    pub game: String,
    pub loader: Option<Component>,
}
impl Requirements {
    fn parse<'a>(entries: impl Iterator<Item = (&'a str, &'a str)>) -> Result<Self> {
        let mut game = None;
        let mut loader = None;
        for (key, version) in entries {
            let v = segment(version)?.to_owned();
            let component = match key {
                "minecraft" | "game" | "net.minecraft" => {
                    game = Some(v);
                    continue;
                }
                "fabric-loader" | "fabric" | "net.fabricmc.fabric-loader" => Component::Fabric(v),
                "quilt-loader" | "quilt" | "org.quiltmc.quilt-loader" => Component::Quilt(v),
                "legacyfabric" => Component::LegacyFabric(v),
                "forge" | "net.minecraftforge" => Component::Forge(v),
                "neoforge" | "net.neoforged" | "net.neoforged.neoforge" => Component::NeoForge(v),
                "org.lwjgl" | "org.lwjgl3" | "net.fabricmc.intermediary" => continue,
                _ => return Err(Error::Invalid("unsupported pack component")),
            };
            if loader.replace(component).is_some() {
                return Err(Error::Invalid("multiple loaders"));
            }
        }
        Ok(Self {
            game: game.ok_or(Error::Invalid("pack game version"))?,
            loader,
        })
    }
}
impl Modrinth {
    pub fn requirements(&self) -> Result<Requirements> {
        Requirements::parse(
            self.dependencies
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str())),
        )
    }
}
impl Pack {
    pub fn requirements(&self) -> Result<Requirements> {
        let mut deps = BTreeMap::new();
        if self.format == Format::CurseForge {
            let mc = &self.manifest["minecraft"];
            deps.insert(
                "minecraft",
                mc["version"]
                    .as_str()
                    .ok_or(Error::Invalid("CurseForge game version"))?,
            );
            if let Some(loaders) = mc["modLoaders"].as_array() {
                for loader in loaders {
                    let (name, v) = loader["id"]
                        .as_str()
                        .and_then(|s| s.split_once('-'))
                        .ok_or(Error::Invalid("CurseForge loader"))?;
                    deps.insert(name, v);
                }
            }
        } else {
            let (field, key) = if self.format == Format::MultiMC {
                ("components", "uid")
            } else {
                ("addons", "id")
            };
            for item in self.manifest[field]
                .as_array()
                .ok_or(Error::Invalid("pack components"))?
            {
                let k = item[key].as_str().ok_or(Error::Invalid("component ID"))?;
                let v = item["version"]
                    .as_str()
                    .ok_or(Error::Invalid("component version"))?;
                deps.insert(k, v);
            }
        }
        Requirements::parse(deps.into_iter())
    }
}
impl Installer<'_> {
    /// Install a pack's game and loader. Forge processors require a trusted installer checksum.
    pub async fn components(
        &self,
        req: &Requirements,
        id: &str,
        platform: &Platform<'_>,
        forge: Option<(&Path, &str)>,
    ) -> Result<()> {
        let game = segment(&req.game)?;
        segment(id)?;
        if id == game && req.loader.is_some() {
            return Err(Error::Invalid("loader instance ID"));
        }
        let root = self.root.to_owned();
        let cancel = self.cancel.clone();
        let repo =
            tokio::task::spawn_blocking(move || Repository::scan(&root, || cancel.is_cancelled()))
                .await??;
        if !repo.instances.contains_key(game) {
            let catalog = self.catalog().await?;
            let release = catalog
                .versions
                .iter()
                .find(|r| r.id == game)
                .ok_or_else(|| Error::Missing(game.to_owned()))?;
            self.vanilla(release, platform).await?;
        } else if id == game {
            self.repair(&repo.resolve(game)?, platform, None).await?;
        }
        match &req.loader {
            None if game == id => Ok(()),
            None => {
                let data = serde_json::json!({"id":id,"inheritsFrom":game});
                self.install_manifest(id, &serde_json::to_vec(&data)?, platform)
                    .await
            }
            Some(Component::Fabric(v)) => self.loader(id, game, Loader::Fabric, v, platform).await,
            Some(Component::Quilt(v)) => self.loader(id, game, Loader::Quilt, v, platform).await,
            Some(Component::LegacyFabric(v)) => {
                self.loader(id, game, Loader::LegacyFabric, v, platform)
                    .await
            }
            Some(loader) => {
                let (java, sha1) =
                    forge.ok_or(Error::Invalid("Forge Java path and installer SHA-1"))?;
                let (dist, version) = match loader {
                    Component::Forge(v) => (
                        Distribution::Forge,
                        if v.starts_with(&format!("{game}-")) {
                            v.clone()
                        } else {
                            format!("{game}-{v}")
                        },
                    ),
                    Component::NeoForge(v) if game == "1.20.1" => {
                        (Distribution::NeoForgeLegacy, v.clone())
                    }
                    Component::NeoForge(v) => (Distribution::NeoForge, v.clone()),
                    _ => return Err(Error::Invalid("loader")),
                };
                let stage = tempfile::tempdir()?;
                let job = dist.artifact(
                    &version,
                    stage.path().join("installer.jar"),
                    sha1.to_owned(),
                )?;
                self.network.fetch(&job, self.cancel).await?;
                self.forge(&job.path, id, java, platform).await
            }
        }
    }
}
