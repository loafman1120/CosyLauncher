use crate::version::compare_versions;
use crate::{
    Error, Result,
    manifest::{Download, Library, Platform},
    repository::Resolved,
    segment,
};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, HashMap},
    io::Read,
    path::{Path, PathBuf},
};

pub struct FileSpec<'a> {
    pub path: PathBuf,
    pub url: Option<String>,
    pub size: Option<u64>,
    pub sha1: Option<&'a str>,
}
impl<'a> FileSpec<'a> {
    fn new(path: PathBuf, d: Option<&'a Download>) -> Self {
        Self {
            path,
            url: d.and_then(|x| x.url.clone()),
            size: d.and_then(|x| x.size),
            sha1: d.and_then(|x| x.sha1.as_deref()),
        }
    }
    /// SHA-1 is used only for compatibility with Mojang metadata.
    pub fn verify(&self) -> Result<()> {
        let mut file = std::fs::File::open(&self.path)?;
        let meta = file.metadata()?;
        if !meta.is_file() || self.size.is_some_and(|s| s != meta.len()) {
            return Err(Error::Integrity(self.path.clone()));
        }
        if let Some(hash) = self.sha1 {
            let mut sha = sha1_smol::Sha1::new();
            let mut buffer = [0u8; 32768];
            loop {
                let n = file.read(&mut buffer)?;
                if n == 0 {
                    break;
                }
                sha.update(&buffer[..n]);
            }
            if !sha.digest().to_string().eq_ignore_ascii_case(hash) {
                return Err(Error::Integrity(self.path.clone()));
            }
        }
        Ok(())
    }
}
#[derive(Deserialize)]
pub struct AssetIndex {
    pub objects: BTreeMap<String, Asset>,
    #[serde(default, rename = "virtual")]
    pub virtual_assets: bool,
    #[serde(default)]
    pub map_to_resources: bool,
}
#[derive(Deserialize)]
pub struct Asset {
    pub hash: String,
    pub size: u64,
}
impl AssetIndex {
    pub fn files(&self, root: &Path) -> Result<Vec<FileSpec<'_>>> {
        let mut seen = std::collections::HashSet::new();
        let mut files = Vec::new();
        for asset in self.objects.values() {
            let hash = &asset.hash;
            if hash.len() != 40 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(Error::Invalid("asset hash"));
            }
            if !seen.insert(hash) {
                continue;
            }
            let key = format!("{}/{hash}", &hash[..2]);
            files.push(FileSpec {
                path: root.join("assets/objects").join(&key),
                url: Some(format!("https://resources.download.minecraft.net/{key}")),
                size: Some(asset.size),
                sha1: Some(hash),
            });
        }
        Ok(files)
    }
}

#[derive(Hash, PartialEq, Eq)]
struct Key<'a> {
    group: &'a str,
    name: &'a str,
    classifier: Option<String>,
    extension: &'a str,
    native: bool,
}
pub struct Dependency<'a> {
    pub file: FileSpec<'a>,
    pub native: bool,
    pub exclude: &'a [String],
    pub version: &'a str,
}
impl Library {
    fn resolve<'a>(
        &'a self,
        root: &Path,
        p: &Platform<'_>,
    ) -> Result<Option<(Key<'a>, Dependency<'a>)>> {
        if !p.allows(&self.rules)? {
            return Ok(None);
        }
        let (coords, ext) = self.name.split_once('@').unwrap_or((&self.name, "jar"));
        let mut parts = coords.split(':');
        let mut next = || segment(parts.next().ok_or(Error::Invalid("library.name"))?);
        let group = next()?;
        let name = next()?;
        let version = next()?;
        let mut classifier = parts.next().map(segment).transpose()?.map(str::to_owned);
        if parts.next().is_some() {
            return Err(Error::Invalid("library.name"));
        }
        segment(ext)?;
        let classifiers = &self.downloads.classifiers;
        let native = self.natives.is_some() || classifiers.keys().any(|k| k.starts_with("native"));
        if native && classifier.is_none() {
            let bits = p.bits.to_string();
            'outer: for suffix in [String::new(), format!("-{}", p.arch), format!("-{bits}")] {
                for prefix in ["", "native-", "natives-"] {
                    let key = format!("{prefix}{}{suffix}", p.os);
                    if let Some(value) = self.natives.as_ref().and_then(|map| map.get(&key)) {
                        classifier = Some(value.replace("${arch}", &bits));
                        break 'outer;
                    }
                    if self.natives.is_none() && classifiers.contains_key(&key) {
                        classifier = Some(key);
                        break 'outer;
                    }
                }
            }
            if classifier.is_none() {
                return Ok(None);
            }
        }
        let download = if native {
            classifier.as_ref().and_then(|c| classifiers.get(c))
        } else {
            self.downloads.artifact.as_ref()
        };
        let suffix = match &classifier {
            Some(c) => format!("-{}", segment(c)?),
            None => String::new(),
        };
        let generated = format!(
            "{}/{name}/{version}/{name}-{version}{suffix}.{ext}",
            group.replace('.', "/")
        );
        let relative = download
            .and_then(|d| d.path.as_deref())
            .unwrap_or(&generated);
        for s in relative.split('/') {
            segment(s)?;
        }
        let mut file = FileSpec::new(root.join("libraries").join(relative), download);
        if file.url.is_none() {
            let base = self
                .url
                .as_deref()
                .unwrap_or("https://libraries.minecraft.net");
            file.url = Some(format!("{}/{relative}", base.trim_end_matches('/')));
        }
        Ok(Some((
            Key {
                group,
                name,
                classifier,
                extension: ext,
                native,
            },
            Dependency {
                file,
                native,
                exclude: &self.extract.exclude,
                version,
            },
        )))
    }
}

impl<'a> Resolved<'a> {
    pub fn logging(&self, root: &Path) -> Result<Option<(FileSpec<'a>, &'a str)>> {
        let Some(log) = self
            .layers
            .iter()
            .rev()
            .find_map(|m| m.logging.get("client"))
        else {
            return Ok(None);
        };
        let path = root.join("assets/log_configs").join(segment(&log.file.id)?);
        Ok(Some((
            FileSpec::new(path, Some(&log.file.file)),
            &log.argument,
        )))
    }
    pub fn index_name(&self) -> &'a str {
        self.layers
            .iter()
            .rev()
            .find_map(|m| m.asset_index.as_ref().map(|i| i.id.as_str()))
            .or_else(|| self.layers.iter().rev().find_map(|m| m.assets.as_deref()))
            .unwrap_or("legacy")
    }
    pub fn asset_index(&self, root: &Path) -> Result<FileSpec<'a>> {
        let id = segment(self.index_name())?;
        let download = self
            .layers
            .iter()
            .rev()
            .find_map(|m| m.asset_index.as_ref().map(|i| &i.file));
        if download.is_none() {
            let hash = match id {
                "1.8" => "f6ad102bcaa53b1a58358f16e376d548d44933ec",
                "14w31a" => "10a2a0e75b03cfb5a7196abbdf43b54f7fa61deb",
                "14w25a" => "32ff354a3be1c4dd83027111e6d79ee4d701d2c0",
                "1.7.4" => "545510a60f526b9aa8a38f9c0bc7a74235d21675",
                "1.7.10" => "1863782e33ce7b584fc45b037325a1964e095d3e",
                "1.7.3" => "f6cf726f4747128d13887010c2cbc44ba83504d9",
                "pre-1.6" => "3d8e55480977e32acd9844e545177e69a52f594b",
                "legacy" => "770572e819335b6c0a053f8378ad88eda189fc14",
                _ => {
                    return Ok(FileSpec::new(
                        root.join("assets/indexes").join(format!("{id}.json")),
                        None,
                    ));
                }
            };
            return Ok(FileSpec {
                path: root.join("assets/indexes").join(format!("{id}.json")),
                url: Some(format!(
                    "https://launchermeta.mojang.com/v1/packages/{hash}/{id}.json"
                )),
                sha1: Some(hash),
                size: None,
            });
        }
        Ok(FileSpec::new(
            root.join("assets/indexes").join(format!("{id}.json")),
            download,
        ))
    }
    pub fn client(&self, root: &Path) -> Result<FileSpec<'a>> {
        let jar = segment(self.jar)?;
        let download = self
            .layers
            .iter()
            .rev()
            .find_map(|m| m.downloads.get("client"));
        Ok(FileSpec::new(
            root.join("versions").join(jar).join(format!("{jar}.jar")),
            download,
        ))
    }
    pub fn dependencies(&self, root: &Path, p: &Platform<'_>) -> Result<Vec<Dependency<'a>>> {
        let mut entries: Vec<Dependency<'a>> = Vec::new();
        let mut positions: HashMap<Key<'a>, usize> = HashMap::new();
        for m in self.layers.iter().rev() {
            for lib in &m.libraries {
                let Some((key, candidate)) = lib.resolve(root, p)? else {
                    continue;
                };
                if let Some(&index) = positions.get(&key) {
                    let old = &entries[index];
                    let quality =
                        |f: &FileSpec<'_>| (f.sha1.is_some(), f.size.is_some(), f.url.is_some());
                    if compare_versions(candidate.version, old.version)
                        .then_with(|| quality(&candidate.file).cmp(&quality(&old.file)))
                        .is_gt()
                    {
                        entries[index] = candidate;
                    }
                } else {
                    positions.insert(key, entries.len());
                    entries.push(candidate);
                }
            }
        }
        let mut removed = std::collections::HashSet::new();
        for (key, &i) in &positions {
            let successor = |group: &str, name: &str, max: Option<&str>| {
                positions
                    .get(&Key {
                        group,
                        name,
                        classifier: None,
                        extension: "jar",
                        native: false,
                    })
                    .is_some_and(|&j| {
                        let v = entries[j].version;
                        !compare_versions(v, entries[i].version).is_lt()
                            && max.is_none_or(|limit| compare_versions(v, limit).is_lt())
                    })
            };
            let replaced = if key.group == "org.lwjgl.lwjgl" {
                successor("org.lwjgl", "lwjgl", None)
            } else if key.native || key.classifier.is_some() || key.extension != "jar" {
                false
            } else {
                match (key.group, key.name) {
                    ("com.ibm.icu", "icu4j-core-mojang") => successor("com.ibm.icu", "icu4j", None),
                    ("net.java.dev.jna", "platform") => {
                        successor("net.java.dev.jna", "jna-platform", None)
                    }
                    ("oshi-project", "oshi-core") => {
                        successor("com.github.oshi", "oshi-common", None)
                            || ["oshi-core", "oshi-core-java11", "oshi-core-java25"]
                                .iter()
                                .any(|name| successor("com.github.oshi", name, Some("6.12.0")))
                    }
                    _ => false,
                }
            };
            if replaced {
                removed.insert(i);
            }
        }
        Ok(entries
            .into_iter()
            .enumerate()
            .filter_map(|(i, e)| (!removed.contains(&i)).then_some(e))
            .collect())
    }
}
