use crate::{Error, InstanceSummary, Result, manifest::Manifest, segment};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

pub struct Instance {
    pub path: PathBuf,
    pub manifest: Manifest,
}
#[derive(Default)]
pub struct Repository {
    pub instances: BTreeMap<String, Instance>,
    pub diagnostics: Vec<(PathBuf, Error)>,
}
pub struct Resolved<'a> {
    pub id: &'a str,
    pub base: &'a str,
    pub jar: &'a str,
    /// Parent first, with each version followed by its patches in priority order.
    pub layers: Vec<&'a Manifest>,
}
impl Repository {
    /// Run on a blocking worker. No repairs or writes are performed.
    pub fn scan(root: &Path, cancelled: impl Fn() -> bool) -> Result<Self> {
        let mut repo = Self::default();
        let versions = root.join("versions");
        let entries = match fs::read_dir(&versions) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(repo),
            Err(e) => return Err(e.into()),
        };
        for entry in entries {
            if cancelled() {
                return Err(Error::Cancelled);
            }
            let entry = match entry {
                Ok(e) => e,
                Err(e) => {
                    repo.diagnostics.push((versions.clone(), e.into()));
                    continue;
                }
            };
            let path = entry.path();
            match entry.file_type() {
                Ok(t) if !t.is_dir() => continue,
                Err(e) => {
                    repo.diagnostics.push((path, e.into()));
                    continue;
                }
                _ => {}
            }
            if let Err(e) = repo.read_instance(&path, &cancelled) {
                if matches!(e, Error::Cancelled) {
                    return Err(e);
                }
                repo.diagnostics.push((path, e));
            }
        }
        Ok(repo)
    }

    fn read_instance(&mut self, dir: &Path, cancelled: &impl Fn() -> bool) -> Result<()> {
        let id = segment(
            dir.file_name()
                .and_then(|s| s.to_str())
                .ok_or(Error::Invalid("directory"))?,
        )?;
        let mut candidates = Vec::new();
        for entry in fs::read_dir(dir)? {
            if cancelled() {
                return Err(Error::Cancelled);
            }
            let entry = entry?;
            let path = entry.path();
            if !path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
                || !entry.file_type()?.is_file()
            {
                continue;
            }
            match fs::read(&path)
                .map_err(Error::from)
                .and_then(|b| Manifest::parse(&b))
            {
                Ok(manifest) if manifest.is_instance() => {
                    candidates.push(Instance { path, manifest })
                }
                Ok(_) => {
                    if path.file_stem() == dir.file_name() {
                        self.diagnostics.push((path, Error::Invalid("mainClass")))
                    }
                }
                Err(e) => self.diagnostics.push((path, e)),
            }
        }
        if candidates.len() > 1 {
            let mut paths: Vec<_> = candidates.into_iter().map(|i| i.path).collect();
            paths.sort();
            return Err(Error::Conflict(paths));
        }
        if let Some(instance) = candidates.pop() {
            if let Some(other) = instance
                .manifest
                .id
                .as_deref()
                .filter(|s| !s.trim().is_empty() && *s != id)
            {
                return Err(Error::IdMismatch(other.to_owned()));
            }
            self.instances.insert(id.to_owned(), instance);
        }
        Ok(())
    }

    pub fn resolve(&self, id: &str) -> Result<Resolved<'_>> {
        let mut seen = HashSet::new();
        let mut chain = Vec::new();
        let mut next = id;
        loop {
            let (key, instance) = self
                .instances
                .get_key_value(next)
                .ok_or_else(|| Error::Missing(next.to_owned()))?;
            if !seen.insert(key) {
                return Err(Error::Cycle(key.to_owned()));
            }
            chain.push((key.as_str(), &instance.manifest));
            let Some(parent) = instance.manifest.inherits_from.as_deref() else {
                break;
            };
            next = segment(parent)?;
        }
        let id = chain[0].0;
        let base = chain[chain.len() - 1].0;
        let mut jar = base;
        let mut layers = Vec::new();
        for (_, m) in chain.into_iter().rev() {
            if let Some(owner) = &m.jar {
                jar = segment(owner)?
            }
            if m.root != Some(true) || m.inherits_from.is_some() || m.patches.is_empty() {
                layers.push(m);
            }
            let start = layers.len();
            layers.extend(&m.patches);
            layers[start..].sort_by_key(|p| p.priority);
        }
        Ok(Resolved {
            id,
            base,
            jar,
            layers,
        })
    }

    pub fn summaries(&self) -> impl Iterator<Item = (&str, Result<InstanceSummary>)> {
        self.instances
            .keys()
            .map(|id| (id.as_str(), self.resolve(id).map(|r| r.summary())))
    }
}
impl Resolved<'_> {
    pub(crate) fn components(&self) -> (&str, BTreeMap<&str, &str>) {
        let mut game = self.base;
        let mut loaders = BTreeMap::new();
        for m in &self.layers {
            if let (Some(id), Some(version)) = (m.id.as_deref(), m.version.as_deref()) {
                match id {
                    "game" | "minecraft" | "net.minecraft" => game = version,
                    "fabric" | "quilt" | "forge" | "cleanroom" | "neoforge" | "optifine"
                    | "liteloader" => {
                        loaders.insert(id, version);
                    }
                    _ => {}
                }
            }
            for lib in &m.libraries {
                let mut parts = lib.name.split(':');
                let (Some(group), Some(artifact), Some(version)) =
                    (parts.next(), parts.next(), parts.next())
                else {
                    continue;
                };
                let name = match (group, artifact) {
                    ("net.fabricmc", "fabric-loader") => "fabric",
                    ("org.quiltmc", "quilt-loader") => "quilt",
                    ("net.minecraftforge", "forge" | "fmlloader") => "forge",
                    ("com.cleanroommc", "cleanroom") => "cleanroom",
                    ("net.neoforged", "neoforge") => "neoforge",
                    ("optifine", "OptiFine") => "optifine",
                    ("com.mumfrey", "liteloader") => "liteloader",
                    ("net.fabricmc", "intermediary") => {
                        game = version;
                        continue;
                    }
                    _ => continue,
                };
                let version = if name == "forge"
                    && let Some((mc, loader)) = version.split_once('-')
                {
                    game = mc;
                    loader
                } else {
                    version
                };
                loaders.insert(name, version);
            }
        }
        (game, loaders)
    }
    pub fn summary(&self) -> InstanceSummary {
        let (game, loaders) = self.components();
        InstanceSummary {
            name: self.id.to_owned(),
            game_version: game.to_owned(),
            loader_version: loaders
                .into_iter()
                .map(|(k, v)| format!("{k} {v}"))
                .collect::<Vec<_>>()
                .join(", "),
        }
    }
}
