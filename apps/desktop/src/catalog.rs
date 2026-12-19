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
    pub fn finish(&mut self, result: launcher_core::Result<ScanReport>) {
        self.selected = 0;
        self.state = match result {
            Ok(report) => State::Ready(report),
            Err(error) => {
                tracing::warn!(%error,"游戏目录扫描失败");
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
    pub fn notice(&self) -> Option<String> {
        match &self.state {
            State::MissingDirectory => Some("无法定位默认游戏目录".into()),
            State::Loading => Some("正在查找游戏版本…".into()),
            State::Failed => Some("无法读取游戏目录".into()),
            State::Ready(report) if report.issues > 0 => Some(format!(
                "扫描发现 {} 个问题，部分版本可能无法显示",
                report.issues
            )),
            State::Ready(report) if report.versions.is_empty() => Some("未找到游戏版本".into()),
            State::Ready(_) => None,
        }
    }
}
