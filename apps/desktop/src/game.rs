use std::path::PathBuf;

use launcher_core::{
    CancellationToken, Error,
    account::Account,
    download::Downloader,
    install::{Installer, Running},
    java::Java,
    launch::Isolation,
    manifest::Platform,
    repository::Repository,
};

#[derive(Clone)]
pub struct Request {
    pub root: PathBuf,
    pub version: String,
    pub account: std::sync::Arc<Account>,
    pub isolation: Isolation,
}

pub enum Failure {
    Java(u32),
    Account,
    Expired,
    Files,
    Version,
    Incompatible,
    Spawn,
    Worker,
    Exit(Option<i32>),
}

pub(crate) fn is_modded(game: &launcher_core::repository::Resolved<'_>) -> bool {
    game.layers.iter().any(|manifest| {
        manifest.id.as_deref().is_some_and(|id| {
            matches!(
                id,
                "fabric" | "quilt" | "forge" | "neoforge" | "optifine" | "liteloader"
            )
        }) || manifest.libraries.iter().any(|library| {
            library.name.starts_with("net.fabricmc:")
                || library.name.starts_with("org.quiltmc:")
                || library.name.starts_with("net.minecraftforge:")
                || library.name.starts_with("net.neoforged:")
                || library.name.starts_with("optifine:")
                || library.name.starts_with("com.mumfrey:liteloader:")
        })
    })
}

impl Request {
    pub async fn start(self) -> Result<Running, Failure> {
        let Self {
            root,
            version,
            account,
            isolation,
        } = self;

        let directory = root.clone();
        let (repo, runtimes) = tokio::task::spawn_blocking(move || {
            (Repository::scan(&directory, || false), Java::discover(&[]))
        })
        .await
        .map_err(|_| Failure::Worker)?;
        let repo = repo.map_err(|_| Failure::Files)?;
        let game = repo.resolve(&version).map_err(|_| Failure::Version)?;
        // Preserve the desktop's current MODDED default. HMCL itself defaults to a
        // shared run directory and enables isolation explicitly during installation.
        // Shared libraries and assets stay in the repository root either way.
        let run = isolation
            .directory(&root, &version, is_modded(&game))
            .map_err(|_| Failure::Version)?;
        let major = game
            .layers
            .iter()
            .rev()
            .find_map(|layer| layer.java_version.as_ref().map(|java| java.major_version))
            .unwrap_or(8);
        let java = runtimes
            .into_iter()
            .find(|java| java.major == major)
            .ok_or(Failure::Java(major))?;
        // The launch button is also the first repair entry point for an instance.
        // Use the regular downloader here so a discovered version can complete its
        // missing libraries and assets before Java is spawned.
        let network = Downloader::new(8, 2, None).map_err(|_| Failure::Worker)?;
        let cancel = CancellationToken::new();
        let installer = Installer {
            root: &root,
            network: &network,
            cancel: &cancel,
        };
        let prepared = installer
            .prepare(
                &game,
                &account,
                &java.gui_binary(),
                &run,
                Platform::current(),
                Default::default(),
            )
            .await
            .map_err(|err| match err {
                Error::Auth("expired Minecraft session") => Failure::Expired,
                Error::Incompatible => Failure::Incompatible,
                Error::Invalid(_) | Error::Parameter(_) => Failure::Version,
                _ => Failure::Files,
            })?;
        prepared.spawn().map_err(|_| Failure::Spawn)
    }
}

pub async fn wait(mut game: Running) -> Result<(), Failure> {
    let status = game.child.wait().await.map_err(|_| Failure::Worker)?;
    if status.success() {
        Ok(())
    } else {
        Err(Failure::Exit(status.code()))
    }
}
