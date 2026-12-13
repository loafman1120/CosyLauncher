use crate::{CancellationToken, Error, Result, segment};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

pub(crate) fn relative(value: &str) -> Result<&Path> {
    for part in value.split('/') {
        segment(part)?;
    }
    Ok(Path::new(value))
}

/// Only extract into private, newly created staging directories.
pub(crate) fn extract(
    path: &Path,
    dir: &Path,
    select: impl Fn(&str) -> Option<String>,
    budget: &mut u64,
    cancel: &CancellationToken,
) -> Result<()> {
    let mut zip = zip::ZipArchive::new(fs::File::open(path)?)?;
    let mut buf = vec![0; 65536];
    for i in 0..zip.len() {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let mut entry = zip.by_index(i)?;
        if entry.is_dir() {
            continue;
        }
        let Some(name) = select(entry.name()) else {
            continue;
        };
        if entry.is_symlink() || entry.enclosed_name().is_none() {
            return Err(Error::Invalid("archive path"));
        }
        let dest = dir.join(relative(&name)?);
        let parent = dest.parent().ok_or(Error::Invalid("archive parent"))?;
        fs::create_dir_all(parent)?;
        let mut out = tempfile::NamedTempFile::new_in(parent)?;
        loop {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let n = entry.read(&mut buf)?;
            if n == 0 {
                break;
            }
            *budget = budget
                .checked_sub(n as u64)
                .ok_or(Error::Invalid("archive output limit"))?;
            out.write_all(&buf[..n])?;
        }
        out.persist(dest).map_err(|e| e.error)?;
    }
    Ok(())
}
pub(crate) async fn natives(
    archives: Vec<(PathBuf, Vec<String>)>,
    cancel: CancellationToken,
) -> Result<tempfile::TempDir> {
    tokio::task::spawn_blocking(move || {
        let dir = tempfile::Builder::new().prefix("cosy-natives-").tempdir()?;
        let mut budget = 512 * 1024 * 1024;
        for (path, exclude) in archives {
            extract(
                &path,
                dir.path(),
                |name| {
                    if name.starts_with("META-INF/")
                        || exclude.iter().any(|prefix| name.starts_with(prefix))
                    {
                        return None;
                    }
                    Some(name.to_owned())
                },
                &mut budget,
                &cancel,
            )?;
        }
        Ok(dir)
    })
    .await?
}
