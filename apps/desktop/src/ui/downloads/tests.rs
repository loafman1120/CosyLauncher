use super::{M, downloads, updated};
use crate::i18n::{AppLocale, I18n};

#[test]
fn compact_counts_follow_locale_thresholds() {
    let en = I18n::from_locale(AppLocale::En).unwrap();
    let zh = I18n::from_locale(AppLocale::ZhHans).unwrap();
    assert_eq!(downloads(&en, 999), "999");
    assert_eq!(downloads(&en, 1000), "1.00K");
    assert_eq!(downloads(&en, 180_000_000), "180.00M");
    assert_eq!(downloads(&en, 1_000_000_000), "1.00B");
    assert_eq!(downloads(&zh, 9999), "9999");
    assert!(downloads(&zh, 10_000).starts_with("1.00 "));
    assert!(downloads(&zh, 180_000_000).starts_with("1.80 "));
}

#[test]
fn relative_time_handles_invalid_dates_and_plural_forms() {
    let en = I18n::from_locale(AppLocale::En).unwrap();
    assert_eq!(updated(&en, "invalid"), None);
    assert_eq!(en.text_count(M::HoursAgo, 1), "1 hour ago");
    assert_eq!(en.text_count(M::DaysAgo, 2), "2 days ago");
}
