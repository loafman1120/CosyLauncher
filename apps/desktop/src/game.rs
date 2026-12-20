use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const MAX_SESSION_LOG_BYTES: u64 = 64 * 1024 * 1024;

use launcher_core::{
    CancellationToken, Error,
    account::Account,
    download::Downloader,
    install::{Installer, Running},
    java::{Java, JavaRepository},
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

pub struct RunningGame {
    exited: String,
    running: Running,
    session_id: u128,
    log: tokio::fs::File,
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
    pub async fn start(self, [started, exited]: [String; 2]) -> Result<RunningGame, Failure> {
        let Self {
            root,
            version,
            account,
            isolation,
        } = self;

        let directory = root.clone();
        let (repo, runtimes) = tokio::task::spawn_blocking(move || {
            let runtimes = dirs::data_local_dir()
                .map(|dir| JavaRepository::new(dir.join("CosyLauncher/java")).discover())
                .transpose()?;
            Ok::<_, Error>((
                Repository::scan(&directory, || false),
                runtimes.unwrap_or_else(|| Java::discover(&[])),
            ))
        })
        .await
        .map_err(|_| Failure::Worker)?
        .map_err(|_| Failure::Files)?;
        let repo = repo.map_err(|_| Failure::Files)?;
        let game = repo.resolve(&version).map_err(|_| Failure::Version)?;
        // Preserve the desktop's current MODDED default. HMCL itself defaults to a
        // shared run directory and enables isolation explicitly during installation.
        // Shared libraries and assets stay in the repository root either way.
        let run = isolation
            .directory(&root, &version, is_modded(&game))
            .map_err(|_| Failure::Version)?;
        let platform = Platform::current();
        let constraints = game.java_constraints(&platform);
        let java = constraints
            .select(&runtimes)
            .ok_or(Failure::Java(constraints.preferred))?;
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
                platform,
                Default::default(),
            )
            .await
            .map_err(|err| match err {
                Error::Auth("expired Minecraft session") => Failure::Expired,
                Error::Incompatible => Failure::Incompatible,
                Error::Invalid(_) | Error::Parameter(_) => Failure::Version,
                _ => Failure::Files,
            })?;
        let log_directory = root.join("logs").join("sessions");
        tokio::fs::create_dir_all(&log_directory)
            .await
            .map_err(|_| Failure::Files)?;
        let session_id = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| Failure::Worker)?
            .as_nanos();
        let log_path = log_directory.join(format!("{session_id}.log"));
        let log = tokio::fs::File::create(&log_path)
            .await
            .map_err(|_| Failure::Files)?;
        let running = prepared.spawn().map_err(|_| Failure::Spawn)?;
        tracing::info!(session_id, version = %version, "{}",started);
        Ok(RunningGame {
            exited,
            running,
            session_id,
            log,
        })
    }
}

pub async fn wait(mut game: RunningGame) -> Result<(), Failure> {
    let mut stdout = game.running.child.stdout.take().ok_or(Failure::Worker)?;
    let mut stderr = game.running.child.stderr.take().ok_or(Failure::Worker)?;
    let mut stdout_buffer = [0_u8; 8192];
    let mut stderr_buffer = [0_u8; 8192];
    let mut stdout_done = false;
    let mut stderr_done = false;
    let mut bytes_written = 0_u64;
    while !stdout_done || !stderr_done {
        tokio::select! {
            result = stdout.read(&mut stdout_buffer), if !stdout_done => {
                let count = result.map_err(|_| Failure::Worker)?;
                if count == 0 {
                    stdout_done = true;
                } else {
                    write_session_log(&mut game.log, b"[stdout] ", &mut bytes_written).await?;
                    write_session_log(&mut game.log, &stdout_buffer[..count], &mut bytes_written).await?;
                    if stdout_buffer[count - 1] != b'\n' {
                        write_session_log(&mut game.log, b"\n", &mut bytes_written).await?;
                    }
                }
            }
            result = stderr.read(&mut stderr_buffer), if !stderr_done => {
                let count = result.map_err(|_| Failure::Worker)?;
                if count == 0 {
                    stderr_done = true;
                } else {
                    write_session_log(&mut game.log, b"[stderr] ", &mut bytes_written).await?;
                    write_session_log(&mut game.log, &stderr_buffer[..count], &mut bytes_written).await?;
                    if stderr_buffer[count - 1] != b'\n' {
                        write_session_log(&mut game.log, b"\n", &mut bytes_written).await?;
                    }
                }
            }
        }
    }
    let status = game
        .running
        .child
        .wait()
        .await
        .map_err(|_| Failure::Worker)?;
    tracing::info!(session_id = game.session_id, exit_code = ?status.code(), "{}",game.exited);
    write_session_log(
        &mut game.log,
        format!("[session] exit={:?}\n", status.code()).as_bytes(),
        &mut bytes_written,
    )
    .await?;
    game.log.flush().await.map_err(|_| Failure::Worker)?;
    if status.success() {
        Ok(())
    } else {
        Err(Failure::Exit(status.code()))
    }
}

async fn write_session_log(
    log: &mut tokio::fs::File,
    bytes: &[u8],
    bytes_written: &mut u64,
) -> Result<(), Failure> {
    let remaining = MAX_SESSION_LOG_BYTES.saturating_sub(*bytes_written);
    let length = usize::try_from(remaining.min(bytes.len() as u64)).map_err(|_| Failure::Worker)?;
    log.write_all(&bytes[..length])
        .await
        .map_err(|_| Failure::Worker)?;
    *bytes_written += length as u64;
    Ok(())
}
