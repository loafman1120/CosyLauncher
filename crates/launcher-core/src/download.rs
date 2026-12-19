//! Bounded asynchronous transfers with same-directory atomic publication.
use crate::{CancellationToken, Error, Result, files::FileSpec};
use sha2::{Digest, Sha512};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tempfile::NamedTempFile;
use tokio::{
    fs,
    io::{AsyncReadExt, AsyncWriteExt},
    sync::{Semaphore, mpsc, watch},
    task::JoinSet,
    time::sleep,
};

#[derive(Clone)]
pub struct Transfer {
    pub path: PathBuf,
    pub urls: Vec<String>,
    pub size: Option<u64>,
    pub sha1: Option<String>,
    pub sha512: Option<String>,
}
impl From<&FileSpec<'_>> for Transfer {
    fn from(f: &FileSpec<'_>) -> Self {
        Self {
            path: f.path.clone(),
            urls: f.url.iter().cloned().collect(),
            size: f.size,
            sha1: f.sha1.map(str::to_owned),
            sha512: None,
        }
    }
}
pub enum Progress {
    Receiving {
        path: PathBuf,
        bytes: u64,
        total: Option<u64>,
    },
    Finished {
        path: PathBuf,
        cached: bool,
    },
}
/// Cumulative counters for one installation. More files become known after parsing the asset index.
#[derive(Clone, Copy, Default)]
pub struct DownloadStats {
    pub planned: usize,
    pub completed: usize,
    pub received: u64,
}

#[derive(Clone)]
pub struct Downloader {
    http: Option<reqwest::Client>,
    limit: usize,
    slots: Arc<Semaphore>,
    stats: Option<watch::Sender<DownloadStats>>,
    retries: u8,
    events: Option<mpsc::Sender<Progress>>,
}
impl Downloader {
    /// Verify cached transfers without creating an HTTP client or fetching missing files.
    pub fn local_only() -> Self {
        let limit = 4;
        Self {
            http: None,
            limit,
            slots: Arc::new(Semaphore::new(limit)),
            stats: None,
            retries: 0,
            events: None,
        }
    }

    fn client(&self) -> Result<&reqwest::Client> {
        self.http.as_ref().ok_or(Error::Invalid("network disabled"))
    }

    pub fn new(limit: usize, retries: u8, events: Option<mpsc::Sender<Progress>>) -> Result<Self> {
        if limit == 0 || limit > Semaphore::MAX_PERMITS {
            return Err(Error::Invalid("concurrency"));
        }
        let http = reqwest::Client::builder()
            .https_only(true)
            .user_agent(concat!("CosyLauncher/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(60))
            .build()?;
        Ok(Self {
            http: Some(http),
            limit,
            slots: Arc::new(Semaphore::new(limit)),
            stats: None,
            retries,
            events,
        })
    }
    /// Share the connection pool and concurrency limit, with independent progress.
    pub fn tracked(&self) -> (Self, watch::Receiver<DownloadStats>) {
        let (tx, rx) = watch::channel(DownloadStats::default());
        (
            Self {
                stats: Some(tx),
                ..self.clone()
            },
            rx,
        )
    }

    async fn get(&self, url: &str) -> Result<reqwest::Response> {
        let response = self.client()?.get(url).send().await?.error_for_status()?;
        if response.status() != reqwest::StatusCode::OK {
            return Err(Error::Invalid("unexpected download response"));
        }
        Ok(response)
    }

    pub async fn metadata<T: serde::de::DeserializeOwned>(
        &self,
        url: &str,
        cancel: &CancellationToken,
    ) -> Result<T> {
        let fetch = async {
            let _slot = self.slots.acquire().await.map_err(|_| Error::Cancelled)?;
            let mut response = self.get(url).await?;
            let mut bytes = Vec::new();
            while let Some(chunk) = response.chunk().await? {
                if bytes.len() + chunk.len() > 32 * 1024 * 1024 {
                    return Err(Error::Invalid("metadata size"));
                }
                bytes.extend_from_slice(&chunk);
            }
            Ok(serde_json::from_slice(&bytes)?)
        };
        tokio::select! {_=cancel.cancelled()=>Err(Error::Cancelled),r=fetch=>r}
    }
    pub async fn batch(&self, jobs: Vec<Transfer>, cancel: &CancellationToken) -> Result<()> {
        let mut paths = std::collections::HashSet::new();
        if jobs.iter().any(|j| !paths.insert(&j.path)) {
            return Err(Error::Invalid("duplicate transfer target"));
        }
        if let Some(stats) = &self.stats {
            stats.send_modify(|s| s.planned += jobs.len());
        }
        let mut workers = JoinSet::new();
        let mut pending = jobs.into_iter();
        loop {
            while workers.len() < self.limit {
                let Some(job) = pending.next() else { break };
                let network = self.clone();
                let token = cancel.clone();
                workers.spawn(async move { network.transfer(&job, &token, false).await });
            }
            let Some(result) = workers.join_next().await else {
                return Ok(());
            };
            if let Err(error) = result.map_err(Error::from).and_then(|r| r) {
                workers.shutdown().await;
                return Err(error);
            }
        }
    }
    pub async fn fetch(&self, job: &Transfer, cancel: &CancellationToken) -> Result<()> {
        if let Some(stats) = &self.stats {
            stats.send_modify(|s| s.planned += 1);
        }
        self.transfer(job, cancel, false).await
    }
    /// User-selected community files must never replace an existing download.
    pub async fn fetch_new(&self, job: &Transfer, cancel: &CancellationToken) -> Result<()> {
        if let Some(stats) = &self.stats {
            stats.send_modify(|s| s.planned += 1);
        }
        self.transfer(job, cancel, true).await
    }
    async fn transfer(
        &self,
        job: &Transfer,
        cancel: &CancellationToken,
        create_only: bool,
    ) -> Result<()> {
        let work = async {
            let _slot = self.slots.acquire().await.map_err(|_| Error::Cancelled)?;
            if create_only && fs::try_exists(&job.path).await? {
                return Err(Error::Conflict(vec![job.path.clone()]));
            }
            let cached = !create_only && job.cached().await?;
            if !cached {
                if self.http.is_none() {
                    return Err(Error::Integrity(job.path.clone()));
                }
                let parent = job.path.parent().ok_or(Error::Invalid("download path"))?;
                fs::create_dir_all(parent).await?;
                let mut last = Error::Integrity(job.path.clone());
                'rounds: for attempt in 0..=self.retries {
                    if attempt > 0 {
                        sleep(Duration::from_millis(250 << attempt.min(5))).await
                    }
                    for url in &job.urls {
                        match self.attempt(job, parent, url).await {
                            Ok(tmp) => {
                                if cancel.is_cancelled() {
                                    return Err(Error::Cancelled);
                                }
                                if create_only {
                                    tmp.persist_noclobber(&job.path).map_err(|e| e.error)?;
                                } else {
                                    tmp.persist(&job.path).map_err(|e| e.error)?;
                                }
                                break 'rounds;
                            }
                            Err(e @ (Error::Http(_) | Error::Integrity(_))) => last = e,
                            Err(e) => return Err(e),
                        }
                    }
                    if attempt == self.retries || job.urls.is_empty() {
                        return Err(last);
                    }
                }
            }
            if let Some(stats) = &self.stats {
                stats.send_modify(|s| s.completed += 1);
            }
            if let Some(events) = &self.events {
                let _ = events.try_send(Progress::Finished {
                    path: job.path.clone(),
                    cached,
                });
            }
            Ok(())
        };
        tokio::select! {biased;_=cancel.cancelled()=>Err(Error::Cancelled),r=work=>r}
    }
    async fn attempt(&self, job: &Transfer, parent: &Path, url: &str) -> Result<NamedTempFile> {
        let mut response = self.get(url).await?;
        let total = job.size.or(response.content_length());
        let tmp = NamedTempFile::new_in(parent)?;
        let mut file = fs::File::from_std(tmp.as_file().try_clone()?);
        let mut state = Integrity::default();
        while let Some(chunk) = response.chunk().await? {
            state.update(&chunk, job);
            if total.is_some_and(|size| state.size > size) {
                return Err(Error::Integrity(job.path.clone()));
            }
            file.write_all(&chunk).await?;
            if let Some(stats) = &self.stats {
                stats.send_modify(|s| s.received += chunk.len() as u64);
            }
            if let Some(events) = &self.events {
                let _ = events.try_send(Progress::Receiving {
                    path: job.path.clone(),
                    bytes: state.size,
                    total,
                });
            }
        }
        if (state.size == 0 && job.size != Some(0)) || !state.matches(job) {
            return Err(Error::Integrity(job.path.clone()));
        }
        file.flush().await?;
        file.sync_all().await?;
        drop(file);
        Ok(tmp)
    }
}
#[derive(Default)]
struct Integrity {
    size: u64,
    sha1: sha1_smol::Sha1,
    sha512: Sha512,
}
impl Integrity {
    fn update(&mut self, data: &[u8], job: &Transfer) {
        self.size += data.len() as u64;
        if job.sha1.is_some() {
            self.sha1.update(data)
        }
        if job.sha512.is_some() {
            self.sha512.update(data)
        }
    }
    fn matches(self, job: &Transfer) -> bool {
        job.size.is_none_or(|s| s == self.size)
            && job
                .sha1
                .as_ref()
                .is_none_or(|s| self.sha1.digest().to_string().eq_ignore_ascii_case(s))
            && job
                .sha512
                .as_ref()
                .is_none_or(|s| hex::encode(self.sha512.finalize()).eq_ignore_ascii_case(s))
    }
}
impl Transfer {
    async fn cached(&self) -> Result<bool> {
        let mut file = match fs::File::open(&self.path).await {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(e.into()),
        };
        let meta = file.metadata().await?;
        if !meta.is_file() {
            return Err(Error::Invalid("download destination"));
        }
        if self.size.is_some_and(|s| s != meta.len()) {
            return Ok(false);
        }
        if self.sha1.is_none() && self.sha512.is_none() {
            return Ok(meta.len() > 0 || self.size == Some(0));
        }
        let mut state = Integrity::default();
        let mut buf = vec![0; 65536];
        loop {
            let n = file.read(&mut buf).await?;
            if n == 0 {
                break;
            }
            state.update(&buf[..n], self);
        }
        Ok(state.matches(self))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cached_job(path: PathBuf) -> Transfer {
        Transfer {
            path,
            urls: vec![],
            size: Some(3),
            sha1: Some("a9993e364706816aba3e25717850c26c9cd0d89d".into()),
            sha512: None,
        }
    }

    #[tokio::test]
    async fn batch_counts_cached_files_across_multiple_waves() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let (network, progress) = Downloader::local_only().tracked();
        let mut jobs = Vec::new();
        for i in 0..=network.limit {
            let path = dir.path().join(i.to_string());
            fs::write(&path, b"abc").await?;
            jobs.push(cached_job(path));
        }
        network.batch(jobs, &CancellationToken::new()).await?;
        let stats = *progress.borrow();
        let count = network.limit + 1;
        assert_eq!(
            (stats.planned, stats.completed, stats.received),
            (count, count, 0)
        );
        Ok(())
    }

    #[tokio::test]
    async fn invalid_cache_and_cancellation_leave_destination_intact() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("client.jar");
        fs::write(&path, b"old").await?;
        let (network, progress) = Downloader::local_only().tracked();
        let cancel = CancellationToken::new();
        let job = cached_job(path.clone());
        assert!(matches!(
            network.fetch(&job, &cancel).await,
            Err(Error::Integrity(_))
        ));
        cancel.cancel();
        assert!(matches!(
            network.batch(vec![job], &cancel).await,
            Err(Error::Cancelled)
        ));
        assert_eq!(progress.borrow().completed, 0);
        assert_eq!(fs::read(path).await?, b"old");
        Ok(())
    }
}
