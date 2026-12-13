use crate::{
    Error, Result,
    manifest::{Argument, Platform, Values},
    repository::Resolved,
};
use std::{
    collections::{BTreeMap, HashSet},
    path::{Path, PathBuf},
};

/// Supply account and optional feature values by placeholder name, without delimiters.
pub struct LaunchOptions<'a> {
    pub root: &'a Path,
    pub java: &'a Path,
    pub directory: &'a Path,
    pub natives: &'a Path,
    pub platform: Platform<'a>,
    pub parameters: BTreeMap<String, String>,
}
/// Arguments may contain credentials. Never log this plan or the resulting command.
pub struct LaunchPlan {
    pub java: PathBuf,
    pub directory: PathBuf,
    pub args: Vec<String>,
    pub required_java: Option<u32>,
}
impl LaunchPlan {
    /// Call only for a trusted installation after preparing dependencies and natives.
    pub fn spawn(&self) -> Result<tokio::process::Child> {
        Ok(tokio::process::Command::new(&self.java)
            .current_dir(&self.directory)
            .args(&self.args)
            .spawn()?)
    }
}

fn path_value(path: &Path) -> Result<&str> {
    path.to_str().ok_or(Error::Invalid("non-UTF8 launch path"))
}

struct Parameters(BTreeMap<String, String>);
impl Parameters {
    fn expand(&self, mut input: &str) -> Result<String> {
        let mut output = String::with_capacity(input.len());
        while let Some((prefix, rest)) = input.split_once("${") {
            let (key, tail) = rest.split_once('}').ok_or(Error::Invalid("placeholder"))?;
            output.push_str(prefix);
            output.push_str(
                self.0
                    .get(key)
                    .ok_or_else(|| Error::Parameter(key.to_owned()))?,
            );
            input = tail;
        }
        output.push_str(input);
        Ok(output)
    }
    fn append(&self, out: &mut Vec<String>, args: &[Argument], p: &Platform<'_>) -> Result<()> {
        for arg in args {
            match arg {
                Argument::Plain(s) => out.push(self.expand(s)?),
                Argument::Conditional { rules, value } if p.allows(rules)? => match value {
                    Values::One(s) => out.push(self.expand(s)?),
                    Values::Many(values) => {
                        for s in values {
                            out.push(self.expand(s)?)
                        }
                    }
                },
                _ => {}
            }
        }
        Ok(())
    }
}

impl Resolved<'_> {
    pub fn launch_plan(&self, options: LaunchOptions<'_>) -> Result<LaunchPlan> {
        let p = &options.platform;
        if !p.allows_iter(self.layers.iter().flat_map(|m| &m.compatibility_rules))? {
            return Err(Error::Incompatible);
        }
        let root = std::path::absolute(options.root)?;
        let directory = std::path::absolute(options.directory)?;
        let natives = std::path::absolute(options.natives)?;
        let jar = self.client(&root)?.path;
        let separator = if p.os == "windows" { ";" } else { ":" };
        let mut classpath = Vec::new();
        let mut seen = HashSet::new();
        for path in self
            .dependencies(&root, p)?
            .into_iter()
            .filter(|d| !d.native)
            .map(|d| d.file.path)
            .chain(std::iter::once(jar.clone()))
        {
            let value = path_value(&path)?;
            if value.contains(separator) {
                return Err(Error::Invalid("classpath"));
            }
            if seen.insert(path.clone()) {
                classpath.push(value.to_owned())
            }
        }
        let mut parameters = options.parameters;
        let assets = root.join("assets");
        let libraries = root.join("libraries");
        let kind = self
            .layers
            .iter()
            .rev()
            .find_map(|m| m.kind.as_deref())
            .unwrap_or("unknown");
        for (key, value) in [
            ("classpath", &*classpath.join(separator)),
            ("classpath_separator", separator),
            ("file_separator", if p.os == "windows" { "\\" } else { "/" }),
            ("library_directory", path_value(&libraries)?),
            ("libraries_directory", path_value(&libraries)?),
            ("primary_jar", path_value(&jar)?),
            ("primary_jar_name", &format!("{}.jar", self.jar)),
            ("natives_directory", path_value(&natives)?),
            ("assets_index_name", self.index_name()),
            ("assets_root", path_value(&assets)?),
            ("game_assets", path_value(&assets)?),
            ("game_directory", path_value(&directory)?),
            ("version_name", self.id),
            ("version_type", kind),
            ("profile_name", "Minecraft"),
            ("launcher_name", "CosyLauncher"),
            ("launcher_version", env!("CARGO_PKG_VERSION")),
            ("user_properties", "{}"),
        ] {
            parameters
                .entry(key.to_owned())
                .or_insert_with(|| value.to_owned());
        }
        if !parameters.contains_key("auth_session")
            && let Some(token) = parameters.get("auth_access_token")
        {
            parameters.insert("auth_session".into(), token.to_owned());
        }
        let values = Parameters(parameters);
        let mut args = vec!["-Dlog4j2.formatMsgNoLookups=true".to_owned()];
        if let Some((file, arg)) = self.logging(&root)? {
            args.push(arg.replace("${path}", path_value(&file.path)?));
        }
        if self.layers.iter().all(|m| m.arguments.jvm.is_none()) {
            if p.os == "windows" {
                args.push("-XX:HeapDumpPath=MojangTricksIntelDriversForPerformance_javaw.exe_minecraft.exe.heapdump".into());
            }
            for s in [
                "-Djava.library.path=${natives_directory}",
                "-Dminecraft.launcher.brand=${launcher_name}",
                "-Dminecraft.launcher.version=${launcher_version}",
                "-cp",
                "${classpath}",
            ] {
                args.push(values.expand(s)?)
            }
        }
        for m in &self.layers {
            if let Some(jvm) = &m.arguments.jvm {
                values.append(&mut args, jvm, p)?
            }
        }
        let main = self
            .layers
            .iter()
            .rev()
            .find_map(|m| m.main_class.as_deref())
            .filter(|s| !s.trim().is_empty() && !s.starts_with('-'))
            .ok_or(Error::Invalid("mainClass"))?;
        args.push(main.to_owned());
        let legacy = self
            .layers
            .iter()
            .rev()
            .find_map(|m| m.minecraft_arguments.as_deref());
        if let Some(raw) = legacy {
            for word in shlex::split(raw).ok_or(Error::Invalid("minecraftArguments"))? {
                args.push(values.expand(&word)?)
            }
        }
        for m in &self.layers {
            values.append(&mut args, &m.arguments.game, p)?
        }
        if legacy.is_some() && p.features.get("has_custom_resolution") == Some(&true) {
            for s in [
                "--width",
                "${resolution_width}",
                "--height",
                "${resolution_height}",
            ] {
                args.push(values.expand(s)?)
            }
        }
        let required_java = self
            .layers
            .iter()
            .rev()
            .find_map(|m| m.java_version.as_ref().map(|v| v.major_version));
        Ok(LaunchPlan {
            java: options.java.to_owned(),
            directory,
            args,
            required_java,
        })
    }
}
