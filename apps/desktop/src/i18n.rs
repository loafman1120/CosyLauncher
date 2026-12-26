use fluent_bundle::{FluentArgs, FluentBundle, FluentResource, types::FluentValue};
use serde::{Deserialize, Serialize};
use std::fmt;
use unic_langid::LanguageIdentifier;

const ZH_HANS: &str = include_str!("../assets/i18n/zh-Hans.ftl");
const EN: &str = include_str!("../assets/i18n/en.ftl");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AppLocale {
    ZhHans,
    En,
}

impl AppLocale {
    pub(crate) const fn language_tag(self) -> &'static str {
        match self {
            Self::ZhHans => "zh-Hans",
            Self::En => "en",
        }
    }

    fn language_id(self) -> LanguageIdentifier {
        match self {
            Self::ZhHans => "zh-Hans".parse().unwrap_or_default(),
            Self::En => "en".parse().unwrap_or_default(),
        }
    }

    pub(crate) fn from_tag(tag: &str) -> Option<Self> {
        let tag = tag.replace('_', "-").parse::<LanguageIdentifier>().ok()?;
        if tag.language == "en" {
            Some(Self::En)
        } else if tag.language == "zh"
            && tag
                .script
                .as_ref()
                .is_none_or(|script| script.as_str() == "Hans")
        {
            Some(Self::ZhHans)
        } else {
            None
        }
    }

    pub(crate) fn from_system() -> Self {
        std::env::var("LANG")
            .ok()
            .and_then(|value| {
                Self::from_tag(
                    value
                        .split('.')
                        .next()
                        .unwrap_or(&value)
                        .replace('_', "-")
                        .as_str(),
                )
            })
            .unwrap_or(Self::ZhHans)
    }
}

macro_rules! messages {
    ($($id:ident => $key:literal),+ $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub(crate) enum MessageId { $($id),+ }

        impl MessageId {
            pub(crate) const fn key(self) -> &'static str {
                match self { $(Self::$id => $key),+ }
            }
            #[cfg(test)]
            const ALL: &'static [Self] = &[$(Self::$id),+];
        }
    };
}

messages! {
    SettingsTitle => "settings-title",
    CurrentVersion => "current-version",
    TargetFolder => "target-folder",
    Fabric => "fabric",
    Forge => "forge",
    Neoforge => "neoforge",
    Quilt => "quilt",
    Curseforge => "curseforge",
    Modrinth => "modrinth",
    Minecraft => "minecraft",
    AppTitle => "app-title",
    NavHome => "nav-home",
    NavDownloads => "nav-downloads",
    NavSettings => "nav-settings",
    NavMore => "nav-more",
    VersionSettings => "version-settings",
    VersionSelection => "version-selection",
    CatalogMissingDirectory => "catalog-missing-directory",
    CatalogLoading => "catalog-loading",
    CatalogFailed => "catalog-failed",
    CatalogIssues => "catalog-issues",
    CatalogEmpty => "catalog-empty",
    Language => "language",
    AccessDenied => "access-denied",
    RateLimit => "rate-limit",
    RequestFailed => "request-failed",
    Cancelled => "cancelled",
    FileExists => "file-exists",
    Integrity => "integrity",
    DirectoryUnavailable => "directory-unavailable",
    SelectLocal => "select-local",
    ResourceUnavailable => "resource-unavailable",
    CurseKey => "curse-key",
    NoResults => "no-results",
    NoFiles => "no-files",
    DirectoryMissing => "directory-missing",
    PreparingFile => "preparing-file",
    TransferProgress => "transfer-progress",
    DownloadComplete => "download-complete",
    KindPack => "kind-pack",
    KindData => "kind-data",
    KindResource => "kind-resource",
    KindShader => "kind-shader",
    CategoryOptimization => "category-optimization",
    CategoryDecoration => "category-decoration",
    CategoryLibrary => "category-library",
    CategoryAdventure => "category-adventure",
    CategoryEquipment => "category-equipment",
    CategoryFood => "category-food",
    CategoryMagic => "category-magic",
    CategoryMobs => "category-mobs",
    CategoryStorage => "category-storage",
    CategoryTechnology => "category-technology",
    CategoryTransportation => "category-transportation",
    CategoryWorldgen => "category-worldgen",
    CategoryUtility => "category-utility",
    CategoryGameMechanics => "category-game-mechanics",
    CategoryManagement => "category-management",
    CategorySocial => "category-social",
    CategoryEconomy => "category-economy",
    CategoryMinigame => "category-minigame",
    CategoryCursed => "category-cursed",
    JustNow => "just-now",
    HoursAgo => "hours-ago",
    DaysAgo => "days-ago",
    All => "all",
    CancelDownload => "cancel-download",
    Loading => "loading",
    LoadMore => "load-more",
    Retry => "retry",
    Vanilla => "vanilla",
    Community => "community",
    Resources => "resources",
    SearchKind => "search-kind",
    Name => "name",
    Source => "source",
    Version => "version",
    Type => "type",
    Search => "search",
    Reset => "reset",
    SaveDownloads => "save-downloads",
    Website => "website",
    CopyName => "copy-name",
    Download => "download",
    StartDownload => "start-download",
    CanAdd => "can-add",
    NotAvailable => "not-available",
    Restricted => "restricted",
    VersionHint => "version-hint",
    Folders => "folders",
    GameFolder => "game-folder",
    AddImport => "add-import",
    NewFolder => "new-folder",
    AddFolder => "add-folder",
    ImportPack => "import-pack",
    LocalVersions => "local-versions",
    LoaderVersions => "loader-versions",
    Overview => "overview",
    Modify => "modify",
    ManageMods => "manage-mods",
    Export => "export",
    Personalize => "personalize",
    Icon => "icon",
    Auto => "auto",
    Category => "category",
    Rename => "rename",
    EditDescription => "edit-description",
    Favorite => "favorite",
    Shortcuts => "shortcuts",
    VersionFolder => "version-folder",
    SavesFolder => "saves-folder",
    ModsFolder => "mods-folder",
    ScreenshotsFolder => "screenshots-folder",
    Advanced => "advanced",
    ExportScript => "export-script",
    Repair => "repair",
    DeleteVersion => "delete-version",
    CredentialStore => "credential-store",
    AuthExpired => "auth-expired",
    CredentialLong => "credential-long",
    CredentialInvalid => "credential-invalid",
    ForgetFailed => "forget-failed",
    ProfileMismatch => "profile-mismatch",
    RenewFailed => "renew-failed",
    LoginRecords => "login-records",
    ClientId => "client-id",
    PublicClient => "public-client",
    XboxProfile => "xbox-profile",
    XboxFamily => "xbox-family",
    XboxAuth => "xbox-auth",
    NoLicense => "no-license",
    NoProfile => "no-profile",
    CodeExpired => "code-expired",
    AuthDeclined => "auth-declined",
    DeniedCode => "denied-code",
    DeniedDevice => "denied-device",
    DeniedRefresh => "denied-refresh",
    DeniedXbox => "denied-xbox",
    DeniedXsts => "denied-xsts",
    DeniedLogin => "denied-login",
    DeniedStore => "denied-store",
    DeniedProfile => "denied-profile",
    DeniedLicense => "denied-license",
    AppRegistration => "app-registration",
    LoginNetwork => "login-network",
    LoginFailed => "login-failed",
    Online => "online",
    Offline => "offline",
    OfflineName => "offline-name",
    TemporaryLogin => "temporary-login",
    SignInAgain => "sign-in-again",
    RetryForget => "retry-forget",
    AddAccount => "add-account",
    SignIn => "sign-in",
    BuyGame => "buy-game",
    GameSite => "game-site",
    LoginTitle => "login-title",
    OpenAgain => "open-again",
    CopyCode => "copy-code",
    DeviceHelp => "device-help",
    EnterCode => "enter-code",
    Restoring => "restoring",
    Renewing => "renewing",
    Forgetting => "forgetting",
    FetchingCode => "fetching-code",
    CancelLogin => "cancel-login",
    Forget => "forget",
    Other => "other",
    LaunchOptions => "launch-options",
    Isolation => "isolation",
    IsolateAll => "isolate-all",
    WindowTitle => "window-title",
    Default => "default",
    CustomInfo => "custom-info",
    Visibility => "visibility",
    KeepOpen => "keep-open",
    Priority => "priority",
    Normal => "normal",
    WindowSize => "window-size",
    Memory => "memory",
    Guides => "guides",
    AutoMemory => "auto-memory",
    CustomMemory => "custom-memory",
    OptimizeMemory => "optimize-memory",
    UsedMemory => "used-memory",
    GameMemory => "game-memory",
    NoHelp => "no-help",
    Help => "help",
    Credits => "credits",
    Toolbox => "toolbox",
    Feedback => "feedback",
    Vote => "vote",
    HelpSearch => "help-search",
    Tutorials => "tutorials",
    TutorialsSummary => "tutorials-summary",
    PackGuide => "pack-guide",
    PackSummary => "pack-summary",
    ResourceGuide => "resource-guide",
    ResourceSummary => "resource-summary",
    SponsorGuide => "sponsor-guide",
    SponsorSummary => "sponsor-summary",
    MinecraftSummary => "minecraft-summary",
    Glossary => "glossary",
    GlossarySummary => "glossary-summary",
    Launcher => "launcher",
    LauncherSummary => "launcher-summary",
    LaunchGame => "launch-game",
    Preparing => "preparing",
    Running => "running",
    Restart => "restart",
    JavaMissing => "java-missing",
    LoginRequired => "login-required",
    InvalidName => "invalid-name",
    FilesInvalid => "files-invalid",
    InvalidVersion => "invalid-version",
    Incompatible => "incompatible",
    SpawnFailed => "spawn-failed",
    WorkerFailed => "worker-failed",
    ExitCode => "exit-code",
    Interrupted => "interrupted",
    InstallCancelled => "install-cancelled",
    VersionConflict => "version-conflict",
    Timeout => "timeout",
    DownloadFailed => "download-failed",
    VerifyFailed => "verify-failed",
    InstallIo => "install-io",
    InstallIncompatible => "install-incompatible",
    WorkerStopped => "worker-stopped",
    ManifestInvalid => "manifest-invalid",
    NoDirectory => "no-directory",
    FetchingVersions => "fetching-versions",
    VersionsEmpty => "versions-empty",
    VersionsFailed => "versions-failed",
    InstallSuccess => "install-success",
    RefreshFailed => "refresh-failed",
    VanillaTitle => "vanilla-title",
    LatestVersion => "latest-version",
    LatestReleaseDescription => "latest-release-description",
    ReleaseGroup => "release-group",
    SnapshotGroup => "snapshot-group",
    OldGroup => "old-group",
    AprilFoolsGroup => "april-fools-group",
    Official => "official",
    Cancelling => "cancelling",
    Installing => "installing",
    InstallProgress => "install-progress",
    CancelInstall => "cancel-install",
    Release => "release",
    Snapshot => "snapshot",
    OldBeta => "old-beta",
    OldAlpha => "old-alpha",
    Installed => "installed",
    Install => "install",
    LanguageName => "language-name",
    KindMod => "kind-mod",
    Instance => "instance",
    InstanceLoader => "instance-loader",
    TransferError => "transfer-error",
    InstallError => "install-error",
    LogStart => "log-start",
    LogScan => "log-scan",
    LogRunning => "log-running",
    LogExit => "log-exit",
    CompactSmall => "compact-small",
    CompactLarge => "compact-large",
    CompactBillion => "compact-billion",
}

#[derive(Debug)]
pub(crate) enum I18nError {
    Resource { locale: AppLocale, error: String },
}

impl fmt::Display for I18nError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Resource { locale, error } => {
                write!(
                    formatter,
                    "invalid {} translation resource: {error}",
                    locale.language_tag()
                )
            }
        }
    }
}

impl std::error::Error for I18nError {}

pub(crate) struct I18n {
    locale: AppLocale,
    zh_hans: FluentBundle<FluentResource>,
    en: FluentBundle<FluentResource>,
}

#[derive(Debug, Deserialize, Serialize)]
struct LocaleConfig {
    schema_version: u32,
    language: String,
}

impl I18n {
    pub(crate) fn new() -> Result<Self, I18nError> {
        Self::from_locale(Self::read_locale())
    }

    pub(crate) fn from_locale(locale: AppLocale) -> Result<Self, I18nError> {
        let zh_hans = Self::make_bundle(AppLocale::ZhHans, ZH_HANS)?;
        let en = Self::make_bundle(AppLocale::En, EN)?;
        Ok(Self {
            locale,
            zh_hans,
            en,
        })
    }

    fn make_bundle(
        locale: AppLocale,
        source: &str,
    ) -> Result<FluentBundle<FluentResource>, I18nError> {
        let resource = FluentResource::try_new(source.to_owned()).map_err(|(_, errors)| {
            I18nError::Resource {
                locale,
                error: errors
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join("; "),
            }
        })?;
        let mut bundle = FluentBundle::new(vec![locale.language_id()]);
        bundle.set_use_isolating(false);
        bundle
            .add_resource(resource)
            .map_err(|errors| I18nError::Resource {
                locale,
                error: errors
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join("; "),
            })?;
        Ok(bundle)
    }

    pub(crate) fn locale(&self) -> AppLocale {
        self.locale
    }

    pub(crate) fn set_locale(&mut self, locale: AppLocale) {
        self.locale = locale;
        if let Err(error) = Self::write_locale(locale) {
            tracing::warn!(%error, "failed to persist language setting");
        }
    }

    pub(crate) fn text(&self, id: MessageId) -> String {
        self.format(id, None)
    }

    pub(crate) fn text_count(&self, id: MessageId, count: usize) -> String {
        let mut args = FluentArgs::new();
        args.set("count", FluentValue::Number(count.into()));
        self.format(id, Some(&args))
    }

    pub(crate) fn with(&self, id: MessageId, values: &[(&str, &str)]) -> String {
        let mut args = FluentArgs::new();
        for &(key, value) in values {
            args.set(key, value);
        }
        self.format(id, Some(&args))
    }

    fn format(&self, id: MessageId, args: Option<&FluentArgs<'_>>) -> String {
        let key = id.key();
        let pattern = self
            .active_bundle()
            .get_message(key)
            .and_then(|message| message.value());
        let Some(pattern) = pattern else {
            tracing::warn!(
                message_id = key,
                locale = self.locale.language_tag(),
                "missing translation"
            );
            return key.to_owned();
        };
        let mut errors = Vec::new();
        let text = self
            .active_bundle()
            .format_pattern(pattern, args, &mut errors)
            .to_string();
        if !errors.is_empty() {
            tracing::warn!(
                message_id = key,
                locale = self.locale.language_tag(),
                ?errors,
                "translation formatting failed"
            );
        }
        text
    }

    fn active_bundle(&self) -> &FluentBundle<FluentResource> {
        match self.locale {
            AppLocale::ZhHans => &self.zh_hans,
            AppLocale::En => &self.en,
        }
    }

    fn config_path() -> Option<std::path::PathBuf> {
        dirs::config_local_dir().map(|directory| directory.join("CosyLauncher").join("config.json"))
    }

    fn read_locale() -> AppLocale {
        let Some(path) = Self::config_path() else {
            return AppLocale::from_system();
        };
        let Ok(bytes) = std::fs::read(path) else {
            return AppLocale::from_system();
        };
        let Ok(config) = serde_json::from_slice::<LocaleConfig>(&bytes) else {
            tracing::warn!("invalid launcher configuration, using system language");
            return AppLocale::from_system();
        };
        if config.schema_version != 1 {
            tracing::warn!(
                schema_version = config.schema_version,
                "unsupported launcher configuration version"
            );
            return AppLocale::from_system();
        }
        AppLocale::from_tag(&config.language).unwrap_or_else(AppLocale::from_system)
    }

    fn write_locale(locale: AppLocale) -> std::io::Result<()> {
        let Some(path) = Self::config_path() else {
            return Ok(());
        };
        let Some(directory) = path.parent() else {
            return Ok(());
        };
        std::fs::create_dir_all(directory)?;
        let config = LocaleConfig {
            schema_version: 1,
            language: locale.language_tag().to_owned(),
        };
        let bytes = serde_json::to_vec_pretty(&config).map_err(std::io::Error::other)?;
        std::fs::write(path, bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::{AppLocale, I18n, MessageId};

    #[test]
    fn language_tag_should_normalize_supported_languages() {
        assert_eq!(AppLocale::from_tag("en-US"), Some(AppLocale::En));
        assert_eq!(AppLocale::from_tag("zh_CN"), Some(AppLocale::ZhHans));
        assert_eq!(AppLocale::from_tag("zh-Hans-CN"), Some(AppLocale::ZhHans));
    }

    #[test]
    fn translation_should_change_after_locale_switch() {
        let mut i18n = I18n::from_locale(AppLocale::ZhHans).expect("bundled resources are valid");
        let home = i18n.text(MessageId::NavHome);
        i18n.locale = AppLocale::En;
        assert_ne!(i18n.text(MessageId::NavHome), home);
        assert_eq!(i18n.text(MessageId::NavHome), "Launch");
    }

    #[test]
    fn resources_cover_all_messages_and_use_matching_arguments() {
        use std::collections::{BTreeMap, BTreeSet};
        fn entries(source: &str) -> BTreeMap<&str, BTreeSet<&str>> {
            let mut result = BTreeMap::new();
            for line in source.lines() {
                if let Some((key, _)) = line.split_once(" = ") {
                    result.insert(
                        key,
                        line.split('$')
                            .skip(1)
                            .filter_map(|arg| arg.split_whitespace().next())
                            .collect(),
                    );
                }
            }
            result
        }
        let zh = entries(super::ZH_HANS);
        assert_eq!(zh, entries(super::EN));
        let demo: serde_json::Value = serde_json::from_str(include_str!("../demo.json")).unwrap();
        let mut keys: BTreeSet<_> = MessageId::ALL.iter().map(|id| id.key()).collect();
        for item in demo["mods"].as_array().unwrap() {
            for field in ["category_key", "description_key"] {
                keys.insert(item[field].as_str().unwrap());
            }
        }
        assert_eq!(keys, zh.keys().copied().collect());
        for locale in [AppLocale::ZhHans, AppLocale::En] {
            let i18n = I18n::from_locale(locale).unwrap();
            for &id in MessageId::ALL {
                let mut args = fluent_bundle::FluentArgs::new();
                for &arg in &zh[id.key()] {
                    args.set(arg, 2);
                }
                let bundle = i18n.active_bundle();
                let pattern = bundle.get_message(id.key()).unwrap().value().unwrap();
                let mut errors = Vec::new();
                let text = bundle.format_pattern(pattern, Some(&args), &mut errors);
                assert!(!text.is_empty() && errors.is_empty(), "{id:?} {errors:?}");
            }
        }
    }
}
