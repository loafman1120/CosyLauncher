//! Foojay Disco v3 metadata and verified archive installation.
use super::{
    Java,
    constraints::{arch, os},
};
use crate::{
    CancellationToken, Error, Result, archive, download::Transfer, install::Installer,
    manifest::Platform, version::compare_versions,
};
use serde::Deserialize;
use sha2::{Digest, Sha256, Sha512};
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
};

const API: &str = "https://api.foojay.io/disco/v3.0";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Distribution {
    Temurin,
    Liberica,
    Zulu,
    GraalVm,
    Semeru,
    Corretto,
}
impl Distribution {
    pub fn name(self) -> &'static str {
        match self {
            Self::Temurin => "temurin",
            Self::Liberica => "liberica",
            Self::Zulu => "zulu",
            Self::GraalVm => "graalvm",
            Self::Semeru => "semeru",
            Self::Corretto => "corretto",
        }
    }
    fn supports(self, kind: PackageType) -> bool {
        match self {
            Self::Liberica | Self::Zulu => true,
            Self::Temurin | Self::Semeru => matches!(kind, PackageType::Jdk | PackageType::Jre),
            _ => kind == PackageType::Jdk,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PackageType {
    Jre,
    Jdk,
    JreFx,
    JdkFx,
}
impl PackageType {
    pub(super) fn new(jdk: bool, fx: bool) -> Self {
        match (jdk, fx) {
            (true, true) => Self::JdkFx,
            (true, false) => Self::Jdk,
            (false, true) => Self::JreFx,
            (false, false) => Self::Jre,
        }
    }
}
#[derive(Deserialize)]
struct Response<T> {
    result: Vec<T>,
}
#[derive(Debug, Deserialize)]
struct Package {
    id: String,
    distribution: String,
    distribution_version: String,
    java_version: String,
    jdk_version: u32,
    release_status: String,
    operating_system: String,
    architecture: String,
    lib_c_type: Option<String>,
    archive_type: String,
    package_type: String,
    javafx_bundled: bool,
    directly_downloadable: bool,
    filename: String,
    size: i64,
}
#[derive(Deserialize)]
struct Info {
    filename: String,
    checksum: String,
    checksum_type: String,
}

#[derive(Debug)]
pub struct Candidate {
    distribution: Distribution,
    kind: PackageType,
    package: Package,
}
impl Candidate {
    pub fn distribution(&self) -> Distribution {
        self.distribution
    }
    pub fn kind(&self) -> PackageType {
        self.kind
    }
    pub fn major(&self) -> u32 {
        self.package.jdk_version
    }
    pub fn version(&self) -> &str {
        &self.package.java_version
    }
    pub fn size(&self) -> u64 {
        self.package.size as u64
    }
    pub fn filename(&self) -> &str {
        &self.package.filename
    }
    pub(super) fn slot(&self) -> String {
        format!(
            "{}-{:?}-{}",
            self.distribution.name(),
            self.kind,
            self.major()
        )
    }
    pub(super) fn id(&self) -> &str {
        &self.package.id
    }
    pub(super) fn matches(&self, p: &Platform<'_>) -> bool {
        let pkg = &self.package;
        os(p.os) == pkg.operating_system
            && arch(p.arch) == arch(&pkg.architecture)
            && pkg.archive_type == archive_type(p)
            && (p.os != "linux" || pkg.lib_c_type.as_deref() == Some(libc()))
    }
}
fn libc() -> &'static str {
    if cfg!(target_env = "musl") {
        "musl"
    } else {
        "glibc"
    }
}
fn archive_type(p: &Platform<'_>) -> &'static str {
    if p.os == "windows" { "zip" } else { "tar.gz" }
}

fn candidates(list: Vec<Package>, distribution: Distribution, p: &Platform<'_>) -> Vec<Candidate> {
    let mut best = BTreeMap::<_, Candidate>::new();
    for pkg in list {
        if pkg.distribution != distribution.name()
            || !pkg.directly_downloadable
            || pkg.release_status != "ga"
            || pkg.size <= 0
            || pkg.size > 1024 * 1024 * 1024
            || pkg.jdk_version == 0
            || pkg.id.len() != 32
            || !pkg.id.bytes().all(|b| b.is_ascii_hexdigit())
            || (distribution == Distribution::Liberica
                && pkg
                    .filename
                    .ends_with(&format!("-lite.{}", archive_type(p))))
        {
            continue;
        }
        let jdk = match pkg.package_type.as_str() {
            "jdk" => true,
            "jre" => false,
            _ => continue,
        };
        let kind = PackageType::new(jdk, pkg.javafx_bundled);
        let candidate = Candidate {
            distribution,
            kind,
            package: pkg,
        };
        if !distribution.supports(kind) || !candidate.matches(p) {
            continue;
        }
        let key = (candidate.major(), kind);
        if best.get(&key).is_none_or(|old| {
            compare_versions(
                &candidate.package.distribution_version,
                &old.package.distribution_version,
            )
            .then_with(|| compare_versions(candidate.version(), old.version()))
            .is_gt()
        }) {
            best.insert(key, candidate);
        }
    }
    best.into_values().collect()
}

impl Installer<'_> {
    /// Latest GA build for each major and package type on the target platform.
    pub async fn disco_candidates(
        &self,
        distribution: Distribution,
        p: &Platform<'_>,
    ) -> Result<Vec<Candidate>> {
        let mut url = reqwest::Url::parse(&format!("{API}/packages"))
            .map_err(|_| Error::Invalid("Disco endpoint"))?;
        url.query_pairs_mut()
            .append_pair("distribution", distribution.name())
            .append_pair("operating_system", os(p.os))
            .append_pair("architecture", arch(p.arch))
            .append_pair("archive_type", archive_type(p))
            .append_pair("directly_downloadable", "true")
            .append_pair("release_status", "ga");
        if p.os == "linux" {
            url.query_pairs_mut().append_pair("lib_c_type", libc());
        }
        let response: Response<Package> = self.network.metadata(url.as_str(), self.cancel).await?;
        Ok(candidates(response.result, distribution, p))
    }

    pub(super) async fn unpack_disco(&self, candidate: &Candidate, root: &Path) -> Result<PathBuf> {
        let url = format!("{API}/ids/{}", candidate.id());
        let response: Response<Info> = self.network.metadata(&url, self.cancel).await?;
        let info = response
            .result
            .into_iter()
            .find(|i| i.filename == candidate.filename())
            .ok_or(Error::Invalid("Disco package metadata"))?;
        let file = root.with_extension("archive");
        let job = Transfer {
            path: file.clone(),
            urls: vec![format!("{url}/redirect")],
            size: Some(candidate.size()),
            sha1: None,
            sha512: None,
        };
        self.network.fetch_new(&job, self.cancel).await?;
        let cancel = self.cancel.clone();
        let dir = root.to_owned();
        tokio::task::spawn_blocking(move || {
            verify(&file, &info)?;
            let home = unpack(&file, &dir, &cancel)?;
            fs::remove_file(file)?;
            Ok(home)
        })
        .await?
    }
}

fn verify(path: &Path, info: &Info) -> Result<()> {
    fn digest<D: Digest>(path: &Path, mut state: D) -> Result<String> {
        let mut input = fs::File::open(path)?;
        let mut buf = vec![0; 65536];
        loop {
            let n = input.read(&mut buf)?;
            if n == 0 {
                break;
            }
            state.update(&buf[..n]);
        }
        Ok(hex::encode(state.finalize()))
    }
    let hash = match info.checksum_type.to_ascii_lowercase().as_str() {
        "sha256" | "sha-256" => digest(path, Sha256::new())?,
        "sha512" | "sha-512" => digest(path, Sha512::new())?,
        _ => return Err(Error::Invalid("Disco checksum algorithm")),
    };
    if !hash.eq_ignore_ascii_case(&info.checksum) {
        return Err(Error::Integrity(path.into()));
    }
    Ok(())
}

fn unpack(file: &Path, root: &Path, cancel: &CancellationToken) -> Result<PathBuf> {
    fs::create_dir(root)?;
    let mut budget = 2 * 1024 * 1024 * 1024u64;
    if cfg!(windows) {
        archive::extract(
            file,
            root,
            |name| Some(name.to_owned()),
            &mut budget,
            cancel,
        )?;
    } else {
        unpack_tar(fs::File::open(file)?, root, cancel, &mut budget)?;
    }
    let mut dirs = vec![root.to_owned()];
    for child in fs::read_dir(root)? {
        let child = child?;
        if child.file_type()?.is_dir() {
            dirs.push(child.path())
        }
    }
    for dir in dirs {
        for home in [dir.join("Contents/Home"), dir] {
            if Java::inspect(&home).is_ok() {
                return Ok(home);
            }
        }
    }
    Err(Error::Invalid("Disco Java home"))
}

fn unpack_tar(
    input: impl Read,
    root: &Path,
    cancel: &CancellationToken,
    budget: &mut u64,
) -> Result<()> {
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(input));
    let mut links = Vec::new();
    for entry in tar.entries()? {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let mut entry = entry?;
        let kind = entry.header().entry_type();
        if kind.is_dir() {
            continue;
        }
        let path = entry.path()?;
        let name = path
            .to_str()
            .ok_or(Error::Invalid("Java archive path"))?
            .trim_start_matches("./");
        let dest = root.join(archive::relative(name)?);
        fs::create_dir_all(dest.parent().ok_or(Error::Invalid("Java archive parent"))?)?;
        if kind.is_file() {
            *budget = budget
                .checked_sub(entry.size())
                .ok_or(Error::Invalid("Java archive output limit"))?;
            let mut out = fs::File::create_new(&dest)?;
            std::io::copy(&mut entry, &mut out)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                out.set_permissions(fs::Permissions::from_mode(entry.header().mode()? & 0o755))?;
            }
        } else if kind.is_symlink() || kind.is_hard_link() {
            let target = entry
                .link_name()?
                .ok_or(Error::Invalid("Java archive link"))?
                .into_owned();
            links.push((dest, target, kind.is_hard_link()));
        } else {
            return Err(Error::Invalid("Java archive entry"));
        }
    }
    let canonical = root.canonicalize()?;
    for (dest, target, hard) in links {
        let base = if hard {
            root
        } else {
            dest.parent().ok_or(Error::Invalid("link parent"))?
        };
        let source = base.join(&target);
        if target.is_absolute()
            || !source.canonicalize()?.starts_with(&canonical)
            || !source.is_file()
        {
            return Err(Error::Invalid("Java archive link"));
        }
        if hard {
            fs::hard_link(source, dest)?
        } else {
            #[cfg(unix)]
            std::os::unix::fs::symlink(target, dest)?;
            #[cfg(windows)]
            return Err(Error::Invalid("unexpected tar link"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn keep_latest_per_kind_and_skip_invalid_packages() {
        let base = json!({"id":"123456789abcdef0123456789abcdef0","distribution":"liberica","distribution_version":"21.0.9","java_version":"21.0.9","jdk_version":21,"release_status":"ga","operating_system":"windows","architecture":"x64","archive_type":"zip","package_type":"jre","javafx_bundled":false,"directly_downloadable":true,"filename":"full.zip","size":1});
        let mut list = vec![base.clone()];
        for (field, value) in [
            ("size", json!(-1)),
            ("architecture", json!("arm64")),
            ("filename", json!("bellsoft-lite.zip")),
            ("release_status", json!("ea")),
            ("operating_system", json!("linux")),
            ("archive_type", json!("tar.gz")),
            ("directly_downloadable", json!(false)),
            ("distribution", json!("temurin")),
            ("package_type", json!("other")),
            ("distribution_version", json!("21.0.10")),
            ("javafx_bundled", json!(true)),
            ("package_type", json!("jdk")),
        ] {
            let mut pkg = base.clone();
            pkg["distribution_version"] = json!("21.0.20");
            pkg[field] = value;
            list.push(pkg)
        }
        let p = Platform {
            os: "windows",
            arch: "amd64",
            bits: 64,
            ..Platform::host("")
        };
        let found = candidates(
            serde_json::from_value(json!(list)).unwrap(),
            Distribution::Liberica,
            &p,
        );
        assert_eq!(found.len(), 3);
        assert_eq!(found[0].package.distribution_version, "21.0.10");
    }

    #[test]
    fn bad_checksum_does_not_pass() -> Result<()> {
        let file = tempfile::NamedTempFile::new()?;
        let mut info = Info {
            filename: "test".into(),
            checksum_type: "sha256".into(),
            checksum: hex::encode(Sha256::digest([])),
        };
        verify(file.path(), &info)?;
        info.checksum.clear();
        assert!(matches!(
            verify(file.path(), &info),
            Err(Error::Integrity(_))
        ));
        Ok(())
    }

    #[test]
    fn tar_enforces_output_budget_and_cancellation() -> Result<()> {
        let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(
            Vec::new(),
            Default::default(),
        ));
        let mut header = tar::Header::new_gnu();
        header.set_mode(0o755);
        header.set_size(4);
        tar.append_data(&mut header, "jdk/bin/java", &b"java"[..])?;
        let bytes = tar.into_inner()?.finish()?;
        let tmp = tempfile::tempdir()?;
        let cancel = CancellationToken::new();
        assert!(unpack_tar(&bytes[..], tmp.path(), &cancel, &mut 3).is_err());
        unpack_tar(&bytes[..], tmp.path(), &cancel, &mut 4)?;
        assert_eq!(fs::read(tmp.path().join("jdk/bin/java"))?, b"java");
        cancel.cancel();
        assert!(matches!(
            unpack_tar(&bytes[..], tmp.path(), &cancel, &mut 4),
            Err(Error::Cancelled)
        ));
        Ok(())
    }
}
