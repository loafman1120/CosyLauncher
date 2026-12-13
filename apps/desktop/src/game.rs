use std::path::PathBuf;

use launcher_core::{
    CancellationToken, Error,
    account::Account,
    download::Downloader,
    install::{Installer, Running},
    java::Java,
    manifest::Platform,
    repository::Repository,
};

pub struct Request {
    pub root: PathBuf,
    pub version: String,
    pub player: String,
}

pub enum Failure {
    Java(u32),
    Account,
    Files,
    Version,
    Incompatible,
    Spawn,
    Worker,
    Exit(Option<i32>),
}

impl Request {
    pub async fn start(self) -> Result<Running, Failure> {
        let Self {
            root,
            version,
            player,
        } = self;
        let account = Account::offline(&player).map_err(|_| Failure::Account)?;
        let directory = root.clone();
        let (repo, runtimes) = tokio::task::spawn_blocking(move || {
            (Repository::scan(&directory, || false), Java::discover(&[]))
        })
        .await
        .map_err(|_| Failure::Worker)?;
        let repo = repo.map_err(|_| Failure::Files)?;
        let game = repo.resolve(&version).map_err(|_| Failure::Version)?;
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
        let installer = Installer {
            root: &root,
            network: &Downloader::local_only(),
            cancel: &CancellationToken::new(),
        };
        let prepared = installer
            .prepare(
                &game,
                &account,
                &java.binary,
                &root,
                Platform::host(""),
                Default::default(),
            )
            .await
            .map_err(|err| match err {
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
