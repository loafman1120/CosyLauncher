use crate::{Error, Result, archive, install::Installer, manifest::Platform, segment};
use std::path::Path;
use tokio::fs;

impl Installer<'_> {
    /// Install standalone OptiFine over an installed vanilla parent using a trusted JAR.
    pub async fn optifine(
        &self,
        installer: &Path,
        game: &str,
        release: &str,
        id: &str,
        java: &Path,
        platform: &Platform<'_>,
    ) -> Result<()> {
        let version = format!("{}_{}", segment(game)?, segment(release)?);
        let installer = std::path::absolute(installer)?;
        let source = installer.clone();
        let cancel = self.cancel.clone();
        let (stage, patcher) = tokio::task::spawn_blocking(move || -> Result<_> {
            let dir = tempfile::tempdir()?;
            let mut budget = 16 * 1024 * 1024;
            let patcher = zip::ZipArchive::new(std::fs::File::open(&source)?)?
                .file_names()
                .any(|name| name == "optifine/Patcher.class");
            archive::extract(
                &source,
                dir.path(),
                |name| {
                    (name.starts_with("launchwrapper") && !name.contains('/'))
                        .then(|| name.to_owned())
                },
                &mut budget,
                &cancel,
            )?;
            Ok((dir, patcher))
        })
        .await??;
        let libs = self.root.join("libraries");
        let coord = format!("optifine:OptiFine:{version}");
        let dst = crate::forge::artifact(&libs, &coord)?;
        let jar = stage.path().join("optifine.jar");
        if patcher {
            let original = stage.path().join("original.jar");
            fs::copy(
                self.root
                    .join("versions")
                    .join(game)
                    .join(format!("{game}.jar")),
                &original,
            )
            .await?;
            let mut cmd = tokio::process::Command::new(java);
            cmd.env_remove("COSY_CURSEFORGE_API_KEY");
            cmd.kill_on_drop(true)
                .current_dir(stage.path())
                .arg("-cp")
                .arg(&installer)
                .arg("optifine.Patcher")
                .arg(original)
                .arg(&installer)
                .arg(&jar);
            let status = tokio::select! {biased;_=self.cancel.cancelled()=>return Err(Error::Cancelled),s=cmd.status()=>s?};
            if !status.success() {
                return Err(Error::Processor(status.code()));
            }
        } else {
            fs::copy(&installer, &jar).await?;
        }
        crate::forge::copy_library(&jar, &dst).await?;
        let mut libraries = vec![serde_json::json!({"name":coord})];
        let wrapper = stage.path().join("launchwrapper-2.0.jar");
        let text = stage.path().join("launchwrapper-of.txt");
        let embedded = if fs::try_exists(&text).await? {
            let raw = fs::read_to_string(&text).await?;
            let ver = segment(raw.trim())?;
            Some((
                format!("optifine:launchwrapper-of:{ver}"),
                stage.path().join(format!("launchwrapper-of-{ver}.jar")),
            ))
        } else if fs::try_exists(&wrapper).await? {
            Some(("optifine:launchwrapper:2.0".to_owned(), wrapper))
        } else {
            None
        };
        let wrapper = if let Some((name, path)) = embedded {
            crate::forge::copy_library(&path, &crate::forge::artifact(&libs, &name)?).await?;
            name
        } else {
            "net.minecraft:launchwrapper:1.12".to_owned()
        };
        libraries.push(serde_json::json!({"name":wrapper}));
        let data = serde_json::json!({"id":segment(id)?,"inheritsFrom":game,"mainClass":"net.minecraft.launchwrapper.Launch","arguments":{"game":["--tweakClass","optifine.OptiFineTweaker"]},"libraries":libraries});
        self.install_manifest(id, &serde_json::to_vec(&data)?, platform)
            .await
    }
}
