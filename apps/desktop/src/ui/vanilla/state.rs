use super::{Cx, Error, Installer, M, Release};
use launcher_core::{
    CancellationToken,
    download::{DownloadStats, Downloader},
    install::Loader,
};

pub(crate) enum Notice {
    Plain(M),
    ListError(M),
    Installed(String, M),
    Failed(String, M),
}

impl Notice {
    pub(crate) fn text(&self, i18n: &crate::i18n::I18n) -> String {
        match self {
            Self::Plain(id) => i18n.text(*id),
            Self::ListError(error) => {
                i18n.with(M::VersionsFailed, &[("error", &i18n.text(*error))])
            }
            Self::Installed(id, message) => i18n.with(*message, &[("id", id)]),
            Self::Failed(id, error) => i18n.with(
                M::InstallError,
                &[("id", id), ("error", &i18n.text(*error))],
            ),
        }
    }
}

pub(crate) struct Vanilla {
    pub(crate) versions: Vec<Release>,
    pub(crate) selected: Option<usize>,
    pub(crate) fabric_selected: bool,
    pub(crate) fabric_versions: Vec<String>,
    pub(crate) fabric_loading: bool,
    pub(crate) network: Option<Downloader>,
    pub(crate) loading: bool,
    pub(crate) active: Option<Installation>,
    pub(crate) message: Option<Notice>,
    pub(crate) expanded: [bool; 5],
}

impl Default for Vanilla {
    fn default() -> Self {
        Self {
            versions: Vec::new(),
            selected: None,
            fabric_selected: false,
            fabric_versions: Vec::new(),
            fabric_loading: false,
            network: None,
            loading: false,
            active: None,
            message: None,
            expanded: [true, true, false, false, false],
        }
    }
}

pub(crate) struct Installation {
    pub(crate) id: String,
    pub(crate) token: CancellationToken,
    pub(crate) stats: DownloadStats,
}

impl Drop for Installation {
    fn drop(&mut self) {
        self.token.cancel();
    }
}

impl Vanilla {
    pub(crate) fn installing(&self) -> bool {
        self.active.is_some()
    }

    pub(crate) fn select_version(&mut self, index: usize, cx: &mut Cx) {
        if index < self.versions.len() {
            self.selected = Some(index);
            self.fabric_selected = false;
            self.fabric_versions.clear();
            cx.notify();
        }
    }

    pub(crate) fn load_fabric(&mut self, cx: &mut Cx) {
        let Some(index) = self.selected else { return };
        let Some(release) = self.versions.get(index) else {
            return;
        };
        let Some(network) = self.network.clone() else {
            return;
        };
        if self.fabric_loading || !self.fabric_versions.is_empty() {
            return;
        }
        self.fabric_selected = true;
        self.fabric_loading = true;
        let game = release.id.clone();
        let task = tokio::spawn(async move {
            let cancel = CancellationToken::new();
            let installer = Installer {
                root: std::path::Path::new("."),
                network: &network,
                cancel: &cancel,
            };
            installer
                .loaders(Loader::Fabric, &game)
                .await
                .map(|entries| {
                    entries
                        .into_iter()
                        .map(|entry| entry.loader.version)
                        .collect::<Vec<_>>()
                })
        });
        cx.spawn(async move |this, cx| {
            let result = task.await.map_err(Error::from).and_then(|result| result);
            let _ = this.update(cx, |app, cx| {
                app.vanilla.fabric_loading = false;
                if let Ok(versions) = result {
                    app.vanilla.fabric_versions = versions;
                }
                cx.notify();
            });
        })
        .detach();
    }
}
