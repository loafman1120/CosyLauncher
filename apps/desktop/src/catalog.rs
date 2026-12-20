use crate::discovery::ScanReport;
use launcher_core::InstanceSummary;
use std::path::{Path, PathBuf};

pub struct Catalog {
    directory: Option<PathBuf>,
    state: State,
    selected: usize,
}

enum State {
    MissingDirectory,
    Loading,
    Ready(ScanReport),
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CatalogNotice {
    MissingDirectory,
    Loading,
    Failed,
    Issues(usize),
    Empty,
}

impl Catalog {
    pub fn new(directory: Option<PathBuf>) -> Self {
        let state = if directory.is_some() {
            State::Loading
        } else {
            State::MissingDirectory
        };
        Self {
            directory,
            state,
            selected: 0,
        }
    }
    pub fn directory(&self) -> Option<&Path> {
        self.directory.as_deref()
    }
    pub fn loading(&self) -> bool {
        matches!(self.state, State::Loading)
    }
    pub fn finish(&mut self, i18n: &crate::i18n::I18n, result: launcher_core::Result<ScanReport>) {
        self.selected = 0;
        self.state = match result {
            Ok(report) => State::Ready(report),
            Err(error) => {
                tracing::warn!(%error,"{}",i18n.text(crate::i18n::MessageId::LogScan));
                State::Failed
            }
        };
    }
    pub fn items(&self) -> &[InstanceSummary] {
        match &self.state {
            State::Ready(report) => &report.versions,
            _ => &[],
        }
    }
    pub fn current(&self) -> Option<&InstanceSummary> {
        self.items().get(self.selected)
    }
    pub fn is_selected(&self, index: usize) -> bool {
        index == self.selected && index < self.items().len()
    }
    pub fn select(&mut self, index: usize) -> bool {
        if index >= self.items().len() {
            return false;
        }
        self.selected = index;
        true
    }
    pub fn notice(&self) -> Option<CatalogNotice> {
        match &self.state {
            State::MissingDirectory => Some(CatalogNotice::MissingDirectory),
            State::Loading => Some(CatalogNotice::Loading),
            State::Failed => Some(CatalogNotice::Failed),
            State::Ready(report) if report.issues > 0 => Some(CatalogNotice::Issues(report.issues)),
            State::Ready(report) if report.versions.is_empty() => Some(CatalogNotice::Empty),
            State::Ready(_) => None,
        }
    }
}
