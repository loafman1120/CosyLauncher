//! Hard bounds apply to every selection. Recommendations only rank usable VMs.
use super::Java;
use crate::{
    manifest::{JavaVersion, Platform},
    repository::Resolved,
    version::compare_versions as cmp,
};

pub(super) fn arch(s: &str) -> &str {
    match s {
        "amd64" | "x86_64" | "x64" => "x64",
        "arm64" | "aarch64" => "aarch64",
        "i386" | "i486" | "i586" | "i686" | "x86" => "x86",
        "arm" | "arm32" => "arm32",
        other => other,
    }
}
pub(super) fn os(s: &str) -> &str {
    match s {
        "Darwin" | "Mac OS X" | "osx" | "macos" => "macos",
        "Windows" | "Windows_NT" | "windows" => "windows",
        "Linux" | "linux" => "linux",
        other => other,
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum JavaWarning {
    ForgeMajor,
    OldJava8,
    ModLauncher,
    LegacyArm,
}

#[derive(Debug)]
pub struct JavaConstraints {
    pub minimum: Option<u32>,
    pub maximum: Option<u32>,
    pub preferred: u32,
    pub component: Option<String>,
    os: String,
    arch: String,
    forge: Option<u32>,
    modlauncher: bool,
    check_update: bool,
    legacy_arm: bool,
}

fn release(game: &str) -> Option<[u32; 3]> {
    if let Some((year, week)) = game.split_once('w')
        && year.len() == 2
        && week.len() == 3
        && week.ends_with(|c: char| c.is_ascii_lowercase())
    {
        let n = year.parse::<u32>().ok()? * 100 + week.get(..2)?.parse::<u32>().ok()?;
        return Some(match n {
            2414.. => [1, 20, 5],
            2138.. => [1, 18, 0],
            2119.. => [1, 17, 0],
            1743.. => [1, 13, 0],
            1402.. => [1, 8, 0],
            1347.. => [1, 7, 3],
            1325.. => [1, 7, 2],
            _ => [1, 5, 0],
        });
    }
    if game.starts_with(['a', 'b']) && game.as_bytes().get(1) == Some(&b'1') {
        return Some([0; 3]);
    }
    let mut fields = game.split(['-', ' ']).next()?.split('.');
    Some([
        fields.next()?.parse().ok()?,
        fields.next()?.parse().ok()?,
        fields.next().unwrap_or("0").parse().ok()?,
    ])
}

impl Resolved<'_> {
    pub fn java_constraints(&self, platform: &Platform<'_>) -> JavaConstraints {
        let (game, components) = self.components();
        let mc = release(game);
        let declared = self
            .layers
            .iter()
            .rev()
            .find_map(|m| m.java_version.as_ref())
            .filter(|v| v.major_version > 0);
        let mut minimum = match (declared, mc) {
            (Some(_), Some(v)) if v < [1, 7, 10] => None,
            (Some(v), _) => Some(v.major_version),
            (_, Some(v)) if v >= [26, 1, 0] => Some(25),
            (_, Some(v)) if v >= [1, 20, 5] => Some(21),
            (_, Some(v)) if v >= [1, 18, 0] => Some(17),
            (_, Some(v)) if v >= [1, 17, 0] => Some(16),
            (_, Some(v)) if v >= [1, 13, 0] => Some(8),
            _ => None,
        };
        let clean = components.get("cleanroom");
        if let Some(version) = clean
            && mc.is_some_and(|v| v[0..2] == [1, 12] && v[2] >= 2)
        {
            let required = if cmp(version.trim_end_matches("-alpha"), "0.5.0").is_lt() {
                21
            } else {
                25
            };
            minimum = minimum.max(Some(required));
        }
        let os = os(platform.os);
        let arch = arch(platform.arch);
        let wrapper = self
            .layers
            .iter()
            .rev()
            .find_map(|m| m.main_class.as_deref())
            == Some("net.minecraft.launchwrapper.Launch")
            && self.layers.iter().flat_map(|m| &m.libraries).any(|l| {
                let mut parts = l.name.split(':');
                parts.nth(1) == Some("launchwrapper")
                    && parts.next().is_some_and(|v| cmp(v, "1.13").is_lt())
            });
        let ceiling = mc.is_some_and(|v| v < [1, 13, 0])
            && declared.is_none_or(|v| v.major_version <= 8)
            && (wrapper || (os == "linux" && arch == "x64" && clean.is_none()));
        let forge = components
            .get("forge")
            .and(mc)
            .and_then(|v| {
                if v <= [1, 7, 2] {
                    Some(7)
                } else if v < [1, 7, 10] {
                    None
                } else if v < [1, 17, 0] {
                    Some(8)
                } else if v < [1, 18, 0] {
                    Some(16)
                } else if v < [1, 20, 5] {
                    Some(17)
                } else {
                    Some(21)
                }
            })
            .filter(|&v| minimum.is_none_or(|min| min <= v));
        let modlauncher = components.get("forge").is_some_and(|v| match game {
            "1.16.3" => !cmp(v, "34.1.27").is_lt(),
            "1.16.4" => true,
            "1.16.5" => !cmp(v, "36.2.23").is_gt(),
            "1.17.1" => !cmp(v, "37.0.60").is_lt() && !cmp(v, "37.0.75").is_gt(),
            _ => false,
        });
        let preferred = forge.or(minimum).unwrap_or(8);
        let component = declared
            .filter(|v| v.major_version == preferred)
            .and_then(|v| v.component.clone())
            .or_else(|| {
                Some(
                    match preferred {
                        8 => "jre-legacy",
                        16 => "java-runtime-alpha",
                        17 => "java-runtime-beta",
                        21 => "java-runtime-delta",
                        25 => "java-runtime-epsilon",
                        _ => return None,
                    }
                    .into(),
                )
            });
        JavaConstraints {
            minimum,
            maximum: ceiling.then_some(8),
            preferred,
            component,
            os: os.into(),
            arch: arch.into(),
            forge,
            modlauncher,
            check_update: mc.is_some_and(|v| v >= [1, 13, 0]),
            legacy_arm: mc.is_some_and(|v| v < [1, 6, 0])
                && matches!(os, "windows" | "macos")
                && arch == "aarch64",
        }
    }
}

impl JavaConstraints {
    pub fn mojang_version(&self) -> Option<JavaVersion> {
        Some(JavaVersion {
            major_version: self.preferred,
            component: Some(self.component.clone()?),
        })
    }
    pub fn accepts_candidate(&self, candidate: &super::Candidate) -> bool {
        self.in_range(candidate.major())
            && candidate.matches(&Platform {
                os: &self.os,
                arch: &self.arch,
                ..Platform::host("")
            })
    }
    fn in_range(&self, major: u32) -> bool {
        self.minimum.is_none_or(|min| major >= min) && self.maximum.is_none_or(|max| major <= max)
    }
    pub fn accepts(&self, j: &Java) -> bool {
        self.in_range(j.major)
            && arch(&j.architecture) == self.arch
            && (j.os.is_empty() || os(&j.os) == self.os)
    }
    pub fn warnings(&self, j: &Java) -> Vec<JavaWarning> {
        let mut warnings = Vec::new();
        if self
            .forge
            .is_some_and(|v| if v == 7 { j.major > 7 } else { j.major != v })
        {
            warnings.push(JavaWarning::ForgeMajor)
        }
        let update = j
            .version
            .split_once('_')
            .or_else(|| j.version.split_once('u'))
            .map_or(0, |(_, n)| {
                n.split(|c: char| !c.is_ascii_digit())
                    .next()
                    .and_then(|v| v.parse::<u32>().ok())
                    .unwrap_or(0)
            });
        if self.check_update && j.major == 8 && update < 51 {
            warnings.push(JavaWarning::OldJava8)
        }
        if self.modlauncher
            && match j.major {
                8 => update >= 321,
                11 => !cmp(&j.version, "11.0.14").is_lt(),
                15 => !cmp(&j.version, "15.0.6").is_lt(),
                17 => !cmp(&j.version, "17.0.2").is_lt(),
                18.. => true,
                _ => false,
            }
        {
            warnings.push(JavaWarning::ModLauncher)
        }
        if self.legacy_arm {
            warnings.push(JavaWarning::LegacyArm)
        }
        warnings
    }

    /// Prefer fewer warnings, the requested major, then its latest patch.
    pub fn select<'a>(&self, runtimes: &'a [Java]) -> Option<&'a Java> {
        let rank = |j: &Java| (self.warnings(j).len(), j.major.abs_diff(self.preferred));
        runtimes.iter().filter(|j| self.accepts(j)).min_by(|a, b| {
            rank(a)
                .cmp(&rank(b))
                .then_with(|| cmp(&b.version, &a.version))
                .then_with(|| a.binary.cmp(&b.binary))
        })
    }
}
