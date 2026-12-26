//! Minecraft accounts, installation, local discovery and launching.
pub mod account;
pub mod addon;
mod archive;
pub mod data;
pub mod diagnostics;
pub mod download;
pub mod forge;
pub mod install;
pub mod java;
pub mod modpack;
mod optifine;
pub mod platform;
pub mod version;
pub use tokio_util::sync::CancellationToken;
pub mod files;
pub mod image;
pub mod launch;
pub mod manifest;
pub mod repository;
pub mod skin;
use serde::Deserialize;
use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("file operation failed")]
    Io(#[from] std::io::Error),
    #[error("invalid JSON")]
    Json(#[from] serde_json::Error),
    #[error("invalid manifest field {0}")]
    Invalid(&'static str),
    #[error("invalid platform expression")]
    Regex(#[from] regex::Error),
    #[error("multiple manifests {0:?}")]
    Conflict(Vec<PathBuf>),
    #[error("manifest ID differs from directory name ({0})")]
    IdMismatch(String),
    #[error("missing version {0}")]
    Missing(String),
    #[error("cyclic inheritance at {0}")]
    Cycle(String),
    #[error("platform excluded by compatibility rules")]
    Incompatible,
    #[error("missing launch parameter {0}")]
    Parameter(String),
    #[error("file integrity mismatch for {0}")]
    Integrity(PathBuf),
    #[error("network request failed")]
    Http(#[source] reqwest::Error),
    #[error("authentication failed during {0}")]
    Auth(&'static str),
    #[error("HTTP 403 during {0:?}")]
    AuthForbidden(account::AuthStage),
    #[error("Xbox authorization failed ({0})")]
    Xbox(u64),
    #[error("system credential storage unavailable")]
    Credential,
    #[error("worker failed")]
    Worker(#[from] tokio::task::JoinError),
    #[error("invalid archive")]
    Archive(#[from] zip::result::ZipError),
    #[error("operation cancelled")]
    Cancelled,
    #[error("Java processor failed with exit code {0:?}")]
    Processor(Option<i32>),
    #[error("invalid NBT data")]
    Nbt(#[from] fastnbt::error::Error),
    #[error("invalid image data")]
    Image(#[source] ::image::ImageError),
    #[error("encoded image exceeds the {0}-byte limit")]
    ImageTooLarge(usize),
}
pub type Result<T> = std::result::Result<T, Error>;
impl From<reqwest::Error> for Error {
    fn from(e: reqwest::Error) -> Self {
        Self::Http(e.without_url())
    }
}

fn segment(value: &str) -> Result<&str> {
    if value.trim().is_empty()
        || matches!(value, "." | "..")
        || value.contains(['/', '\\', ':', '\0'])
        || value.ends_with(['.', ' '])
    {
        return Err(Error::Invalid("path segment"));
    }
    Ok(value)
}

#[derive(Deserialize)]
pub struct InstanceSummary {
    pub name: String,
    pub game_version: String,
    pub loader_version: String,
}
