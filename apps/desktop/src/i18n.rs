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

    pub(crate) const fn display_name(self) -> &'static str {
        match self {
            Self::ZhHans => "简体中文",
            Self::En => "English",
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MessageId {
    AppTitle,
    NavHome,
    NavDownloads,
    NavSettings,
    NavMore,
    VersionSettings,
    VersionSelection,
    CatalogMissingDirectory,
    CatalogLoading,
    CatalogFailed,
    CatalogIssues,
    CatalogEmpty,
    Language,
}

impl MessageId {
    const fn key(self) -> &'static str {
        match self {
            Self::AppTitle => "app-title",
            Self::NavHome => "nav-home",
            Self::NavDownloads => "nav-downloads",
            Self::NavSettings => "nav-settings",
            Self::NavMore => "nav-more",
            Self::VersionSettings => "version-settings",
            Self::VersionSelection => "version-selection",
            Self::CatalogMissingDirectory => "catalog-missing-directory",
            Self::CatalogLoading => "catalog-loading",
            Self::CatalogFailed => "catalog-failed",
            Self::CatalogIssues => "catalog-issues",
            Self::CatalogEmpty => "catalog-empty",
            Self::Language => "language",
        }
    }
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

    fn from_locale(locale: AppLocale) -> Result<Self, I18nError> {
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
        assert_eq!(i18n.text(MessageId::NavHome), "启动");
        i18n.set_locale(AppLocale::En);
        assert_eq!(i18n.text(MessageId::NavHome), "Launch");
        i18n.set_locale(AppLocale::ZhHans);
    }

    #[test]
    fn count_should_be_formatted_without_sentence_concatenation() {
        let i18n = I18n::from_locale(AppLocale::ZhHans).expect("bundled resources are valid");
        assert_eq!(
            i18n.text_count(MessageId::CatalogIssues, 3),
            "扫描发现 3 个问题，部分版本可能无法显示"
        );
    }
}
