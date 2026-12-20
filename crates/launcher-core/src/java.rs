//! Java discovery, Minecraft compatibility and managed Mojang and Foojay runtimes.
use crate::{
    Error, Result, archive::relative, download::Transfer, install::Installer, manifest::JavaVersion,
};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};
use tokio::fs;

const RUNTIMES: &str = "https://piston-meta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";
mod constraints;
mod disco;
mod repository;
pub use constraints::{JavaConstraints, JavaWarning};
pub use disco::{Candidate, Distribution, PackageType};
pub use repository::JavaRepository;

#[derive(Debug)]
pub struct Java {
    pub version: String,
    pub vendor: String,
    pub os: String,
    pub package: PackageType,
    pub binary: PathBuf,
    pub major: u32,
    pub architecture: String,
}
pub fn major(version: &str) -> Option<u32> {
    version
        .strip_prefix("1.")
        .unwrap_or(version)
        .split(|c: char| !c.is_ascii_digit())
        .next()?
        .parse::<u32>()
        .ok()
        .filter(|&v| v > 0)
}
// Mojang jlink images can omit both OS_ARCH and OS_NAME.
fn binary_platform(path: &Path) -> Option<(&'static str, &'static str)> {
    use object::{Architecture, BinaryFormat, Object};
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(16 * 1024 * 1024)
        .read_to_end(&mut bytes)
        .ok()?;
    let file = object::File::parse(bytes.as_slice()).ok()?;
    let arch = match file.architecture() {
        Architecture::I386 => "x86",
        Architecture::X86_64 => "x86_64",
        Architecture::Aarch64 => "aarch64",
        Architecture::Arm => "arm",
        Architecture::Riscv64 => "riscv64",
        Architecture::S390x => "s390x",
        _ => return None,
    };
    let os = match file.format() {
        BinaryFormat::Pe => "windows",
        BinaryFormat::MachO => "macos",
        BinaryFormat::Elf => "linux",
        _ => return None,
    };
    Some((os, arch))
}

impl Java {
    /// Return the GUI Java entry point on Windows when the runtime provides one.
    /// `javaw.exe` suppresses the separate console window for desktop games.
    pub fn gui_binary(&self) -> PathBuf {
        #[cfg(windows)]
        {
            let javaw = self.binary.with_file_name("javaw.exe");
            if javaw.is_file() {
                return javaw;
            }
        }
        self.binary.clone()
    }

    pub fn inspect(home: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(home.join("release"))?;
        let get = |key: &str| {
            text.lines()
                .find_map(|s| s.strip_prefix(key))
                .map(|v| v.trim_matches('"'))
        };
        let version = get("JAVA_VERSION=").ok_or(Error::Invalid("JAVA_VERSION"))?;
        let major = major(version).ok_or(Error::Invalid("JAVA_VERSION"))?;
        let binary = home.join(if cfg!(windows) {
            "bin/java.exe"
        } else {
            "bin/java"
        });
        if !binary.is_file() {
            return Err(Error::Invalid("Java executable"));
        }
        let (os, architecture) = match (get("OS_NAME="), get("OS_ARCH=")) {
            (Some(os), Some(arch)) => (os, arch),
            (os, arch) => binary_platform(&binary)
                .unwrap_or((os.unwrap_or_default(), arch.unwrap_or_default())),
        };
        let jdk = home
            .join(if cfg!(windows) {
                "bin/javac.exe"
            } else {
                "bin/javac"
            })
            .is_file();
        let fx = get("MODULES=").is_some_and(|v| v.contains("javafx."))
            || home.join("lib/ext/jfxrt.jar").is_file()
            || home.join("jre/lib/ext/jfxrt.jar").is_file();
        Ok(Self {
            version: version.into(),
            vendor: get("IMPLEMENTOR=").unwrap_or_default().into(),
            os: os.into(),
            package: PackageType::new(jdk, fx),
            binary,
            major,
            architecture: architecture.into(),
        })
    }
    pub fn discover(extra: &[PathBuf]) -> Vec<Self> {
        let mut homes = extra.to_vec();
        if let Some(home) = std::env::var_os("JAVA_HOME") {
            homes.push(home.into())
        }
        if let Some(path) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path) {
                if let Ok(binary) = dir
                    .join(if cfg!(windows) { "java.exe" } else { "java" })
                    .canonicalize()
                    && let Some(home) = binary.parent().and_then(Path::parent)
                {
                    homes.push(home.to_owned())
                }
            }
        }
        let mut roots = Vec::new();
        #[cfg(windows)]
        {
            for key in [
                "ProgramFiles",
                "ProgramFiles(x86)",
                "ProgramW6432",
                "LOCALAPPDATA",
            ] {
                if let Some(dir) = std::env::var_os(key) {
                    let mut dir = PathBuf::from(dir);
                    if key == "LOCALAPPDATA" {
                        dir.push("Programs")
                    }
                    roots.extend(
                        [
                            "Java",
                            "Eclipse Adoptium",
                            "Microsoft",
                            "BellSoft",
                            "Amazon Corretto",
                            "Zulu",
                            "Semeru",
                            "IBM",
                            "GraalVM",
                            "AdoptOpenJDK",
                        ]
                        .map(|name| dir.join(name)),
                    );
                }
            }
            for prefix in [r"SOFTWARE\JavaSoft", r"SOFTWARE\WOW6432Node\JavaSoft"] {
                for kind in [
                    "JDK",
                    "JRE",
                    "Java Development Kit",
                    "Java Runtime Environment",
                ] {
                    if let Ok(key) =
                        windows_registry::LOCAL_MACHINE.open(format!(r"{prefix}\{kind}"))
                        && let Ok(keys) = key.keys()
                    {
                        for child in keys {
                            if let Ok(home) = key.open(child).and_then(|k| k.get_string("JavaHome"))
                            {
                                homes.push(home.into());
                            }
                        }
                    }
                }
            }
        }
        #[cfg(target_os = "linux")]
        roots.extend(
            ["/usr/lib/jvm", "/usr/java", "/opt/java", "/usr/lib64/jvm"].map(PathBuf::from),
        );
        #[cfg(target_os = "macos")]
        roots.push(PathBuf::from("/Library/Java/JavaVirtualMachines"));
        if let Some(home) = std::env::home_dir() {
            roots.extend([".jdks", ".sdkman/candidates/java", ".jabba/jdk"].map(|p| home.join(p)));
            #[cfg(target_os = "macos")]
            roots.push(home.join("Library/Java/JavaVirtualMachines"));
        }
        for dir in roots {
            if let Ok(children) = std::fs::read_dir(dir) {
                for entry in children.flatten() {
                    homes.push(entry.path());
                    homes.push(entry.path().join("Contents/Home"))
                }
            }
        }
        let mut homes: Vec<_> = homes.iter().filter_map(|p| p.canonicalize().ok()).collect();
        homes.sort();
        homes.dedup();
        let mut found: Vec<_> = homes.iter().filter_map(|p| Self::inspect(p).ok()).collect();
        found.sort_by_key(|j| j.major);
        found
    }
}
#[derive(Deserialize)]
struct Package {
    manifest: Remote,
    version: Version,
}
#[derive(Deserialize)]
struct Version {
    name: String,
}
#[derive(Deserialize)]
struct Remote {
    url: String,
    sha1: String,
    size: u64,
}
impl Remote {
    fn transfer(self, path: PathBuf) -> Transfer {
        Transfer {
            path,
            urls: vec![self.url],
            sha1: Some(self.sha1),
            size: Some(self.size),
            sha512: None,
        }
    }
}
#[derive(Deserialize)]
struct Runtime {
    files: BTreeMap<String, Item>,
}
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Item {
    Directory,
    File {
        downloads: BTreeMap<String, Remote>,
        #[serde(default)]
        executable: bool,
    },
    Link {
        target: String,
    },
}

impl Installer<'_> {
    /// Install into a new directory. Use Mojang platform names such as windows-x64.
    pub async fn runtime(
        &self,
        dest: &Path,
        platform: &str,
        required: &JavaVersion,
    ) -> Result<Java> {
        let component = required
            .component
            .as_deref()
            .ok_or(Error::Invalid("Java component"))?;
        let mut catalog: BTreeMap<String, BTreeMap<String, Vec<Package>>> =
            self.network.metadata(RUNTIMES, self.cancel).await?;
        let package = catalog
            .get_mut(platform)
            .and_then(|p| p.remove(component))
            .and_then(|list| {
                list.into_iter()
                    .find(|p| major(&p.version.name).is_some_and(|v| v >= required.major_version))
            })
            .ok_or(Error::Invalid("Java platform or version"))?;
        let parent = dest.parent().ok_or(Error::Invalid("Java home"))?;
        fs::create_dir_all(parent).await?;
        if fs::try_exists(dest).await? {
            return Err(Error::Conflict(vec![dest.into()]));
        }
        let stage = tempfile::tempdir_in(parent)?;
        let index = stage.path().join("index.json");
        self.network
            .fetch(&package.manifest.transfer(index.clone()), self.cancel)
            .await?;
        let runtime: Runtime = serde_json::from_slice(&fs::read(index).await?)?;
        let root = stage.path().join("runtime");
        let mut jobs = Vec::new();
        let mut executables = Vec::new();
        let mut links = Vec::new();
        for (name, item) in runtime.files {
            let path = root.join(relative(&name)?);
            match item {
                Item::Directory => fs::create_dir_all(path).await?,
                Item::File {
                    mut downloads,
                    executable,
                } => {
                    if executable {
                        executables.push(path.clone())
                    }
                    jobs.push(
                        downloads
                            .remove("raw")
                            .ok_or(Error::Invalid("runtime raw file"))?
                            .transfer(path),
                    )
                }
                Item::Link { target } => links.push((path, target)),
            }
        }
        self.network.batch(jobs, self.cancel).await?;
        #[cfg(unix)]
        for path in executables {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).await?;
        }
        let canonical = fs::canonicalize(&root).await?;
        for (path, target) in links {
            let dir = path.parent().ok_or(Error::Invalid("runtime link"))?;
            fs::create_dir_all(dir).await?;
            if Path::new(&target).is_absolute()
                || !fs::canonicalize(dir.join(&target))
                    .await?
                    .starts_with(&canonical)
            {
                return Err(Error::Invalid("runtime link target"));
            }
            #[cfg(unix)]
            fs::symlink(target, path).await?;
            #[cfg(windows)]
            fs::copy(dir.join(target), path).await?;
        }
        let sub = if platform.starts_with("mac-os") {
            "jre.bundle/Contents/Home"
        } else {
            ""
        };
        let mut java = Java::inspect(&root.join(sub))?;
        if java.major < required.major_version {
            return Err(Error::Invalid("installed Java version"));
        }
        java.binary = dest.join(
            java.binary
                .strip_prefix(&root)
                .map_err(|_| Error::Invalid("Java binary"))?,
        );
        if self.cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        fs::rename(root, dest).await?;
        Ok(java)
    }
}

#[cfg(test)]
mod tests;
