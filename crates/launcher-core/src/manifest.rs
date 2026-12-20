use crate::Result;
use serde::Deserialize;
use std::collections::BTreeMap;

pub type Features = BTreeMap<String, bool>;
pub struct Platform<'a> {
    pub os: &'a str,
    pub arch: &'a str,
    pub version: &'a str,
    pub bits: u8,
    pub features: Features,
}
impl Platform<'static> {
    /// Detect the host for Mojang rules without probing hardware.
    pub fn current() -> Self {
        Self::host(
            crate::platform::operating_system()
                .rule_version
                .as_deref()
                .unwrap_or_default(),
        )
    }
}
impl<'a> Platform<'a> {
    pub fn host(version: &'a str) -> Self {
        let os = match std::env::consts::OS {
            "macos" => "osx",
            other => other,
        };
        let arch = match std::env::consts::ARCH {
            "x86_64" => "amd64",
            other => other,
        };
        Self {
            os,
            arch,
            version,
            bits: usize::BITS as u8,
            features: Features::new(),
        }
    }
    pub fn runtime_key(&self) -> Result<&'static str> {
        match (self.os, self.arch, self.bits) {
            ("windows", "aarch64" | "arm64", _) => Ok("windows-arm64"),
            ("windows", "amd64" | "x86_64" | "x64", 64) => Ok("windows-x64"),
            ("windows", "i386" | "x86" | "i686", 32) => Ok("windows-x86"),
            ("osx", "aarch64" | "arm64", _) => Ok("mac-os-arm64"),
            ("osx", "amd64" | "x86_64" | "x64", 64) => Ok("mac-os"),
            ("linux", "amd64" | "x86_64" | "x64", 64) => Ok("linux"),
            ("linux", "x86" | "i386", 32) => Ok("linux-i386"),
            _ => Err(crate::Error::Invalid("Mojang runtime platform")),
        }
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Action {
    Allow,
    Disallow,
}
#[derive(Deserialize)]
struct Os {
    name: Option<String>,
    arch: Option<String>,
    version: Option<String>,
}
#[derive(Deserialize)]
pub struct Rule {
    action: Action,
    os: Option<Os>,
    #[serde(default)]
    features: Features,
}
impl Platform<'_> {
    pub fn allows(&self, rules: &[Rule]) -> Result<bool> {
        self.allows_iter(rules.iter())
    }
    pub(crate) fn allows_iter<'a>(&self, rules: impl Iterator<Item = &'a Rule>) -> Result<bool> {
        let mut rules = rules.peekable();
        let mut permitted = rules.peek().is_none();
        for rule in rules {
            if rule
                .features
                .iter()
                .any(|(k, v)| self.features.get(k) != Some(v))
            {
                continue;
            }
            if let Some(os) = &rule.os {
                if os.name.as_deref().is_some_and(|name| name != self.os) {
                    continue;
                }
                if !matches_pattern(os.arch.as_deref(), self.arch)?
                    || !matches_pattern(os.version.as_deref(), self.version)?
                {
                    continue;
                }
            }
            permitted = matches!(rule.action, Action::Allow);
        }
        Ok(permitted)
    }
}
fn matches_pattern(pattern: Option<&str>, value: &str) -> Result<bool> {
    let Some(pattern) = pattern else {
        return Ok(true);
    };
    Ok(regex::Regex::new(&format!(r"\A(?:{pattern})\z"))?.is_match(value))
}

#[derive(Deserialize)]
#[serde(untagged)]
pub enum Values {
    One(String),
    Many(Vec<String>),
}
#[derive(Deserialize)]
#[serde(untagged)]
pub enum Argument {
    Plain(String),
    Conditional { rules: Vec<Rule>, value: Values },
}
#[derive(Deserialize, Default)]
pub struct Arguments {
    pub jvm: Option<Vec<Argument>>,
    #[serde(default)]
    pub game: Vec<Argument>,
}
#[derive(Deserialize, Default)]
pub struct Download {
    pub url: Option<String>,
    pub path: Option<String>,
    pub size: Option<u64>,
    pub sha1: Option<String>,
}
#[derive(Deserialize)]
pub struct IndexInfo {
    pub id: String,
    #[serde(flatten)]
    pub file: Download,
}
#[derive(Deserialize)]
pub struct Logging {
    pub argument: String,
    pub file: IndexInfo,
}
#[derive(Deserialize, Default)]
pub struct LibraryDownloads {
    pub artifact: Option<Download>,
    #[serde(default)]
    pub classifiers: BTreeMap<String, Download>,
}
#[derive(Deserialize, Default)]
pub struct Extract {
    #[serde(default)]
    pub exclude: Vec<String>,
}
#[derive(Deserialize)]
pub struct Library {
    pub name: String,
    pub url: Option<String>,
    pub natives: Option<BTreeMap<String, String>>,
    #[serde(default)]
    pub extract: Extract,
    #[serde(default)]
    pub rules: Vec<Rule>,
    #[serde(default)]
    pub downloads: LibraryDownloads,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JavaVersion {
    pub major_version: u32,
    pub component: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub id: Option<String>,
    pub version: Option<String>,
    pub priority: Option<i32>,
    pub root: Option<bool>,
    pub inherits_from: Option<String>,
    pub jar: Option<String>,
    pub main_class: Option<String>,
    pub minecraft_arguments: Option<String>,
    #[serde(default)]
    pub arguments: Arguments,
    pub assets: Option<String>,
    pub asset_index: Option<IndexInfo>,
    pub java_version: Option<JavaVersion>,
    #[serde(default)]
    pub logging: BTreeMap<String, Logging>,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    #[serde(default)]
    pub downloads: BTreeMap<String, Download>,
    #[serde(default)]
    pub libraries: Vec<Library>,
    #[serde(default)]
    pub compatibility_rules: Vec<Rule>,
    #[serde(default)]
    pub patches: Vec<Manifest>,
}
impl Manifest {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        Ok(serde_json::from_slice(bytes)?)
    }
    pub fn is_instance(&self) -> bool {
        self.main_class
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
            || self.inherits_from.is_some()
            || !self.patches.is_empty()
    }
}
