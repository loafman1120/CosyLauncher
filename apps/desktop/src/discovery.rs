use launcher_core::{InstanceSummary, Result, repository::Repository};
use std::path::{Path, PathBuf};

pub struct ScanReport {
    pub versions: Vec<InstanceSummary>,
    pub issues: usize,
}

pub fn scan(root: &Path) -> Result<ScanReport> {
    let repo = Repository::scan(root, || false)?;
    let mut issues = repo.diagnostics.len();
    let mut versions = Vec::new();
    for (_, summary) in repo.summaries() {
        match summary {
            Ok(version) => versions.push(version),
            Err(_) => issues += 1,
        }
    }

    Ok(ScanReport { versions, issues })
}

pub fn default_directory() -> Option<PathBuf> {
    #[cfg(windows)]
    let root = std::env::var_os("APPDATA")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)?
        .join(".minecraft");
    #[cfg(target_os = "macos")]
    let root = std::env::home_dir()?.join("Library/Application Support/minecraft");
    #[cfg(not(any(windows, target_os = "macos")))]
    let root = std::env::home_dir()?.join(".minecraft");
    Some(root)
}
