use super::{Release, ReleaseGroup, Vanilla, group_indices, release_date, release_group};

fn release(id: &str, kind: &str) -> Release {
    Release {
        id: id.into(),
        url: String::new(),
        sha1: String::new(),
        kind: kind.into(),
        release_time: String::new(),
    }
}

#[test]
fn latest_version_also_appears_in_its_release_group() {
    let versions = [release("1.21.4", "release"), release("1.20.6", "release")];
    assert_eq!(group_indices(&versions, ReleaseGroup::Latest), vec![0]);
    assert_eq!(group_indices(&versions, ReleaseGroup::Release), vec![0, 1]);
}

#[test]
fn release_group_classifies_snapshot_variants() {
    assert_eq!(
        release_group(&release("24w14potato", "snapshot")),
        ReleaseGroup::AprilFools
    );
    assert_eq!(
        release_group(&release("24w13a", "snapshot")),
        ReleaseGroup::Snapshot
    );
    assert_eq!(
        release_group(&release("b1.7.3", "old_beta")),
        ReleaseGroup::Old
    );
}

#[test]
fn empty_catalog_has_no_group_rows() {
    for group in ReleaseGroup::ALL {
        assert!(group_indices(&[], group).is_empty());
    }
}

#[test]
fn latest_snapshot_stays_in_snapshot_group() {
    let versions = [release("25w10a", "snapshot"), release("1.21.4", "release")];
    assert_eq!(group_indices(&versions, ReleaseGroup::Latest), vec![0]);
    assert_eq!(group_indices(&versions, ReleaseGroup::Snapshot), vec![0]);
    assert_eq!(group_indices(&versions, ReleaseGroup::Release), vec![1]);
}

#[test]
fn unknown_release_type_falls_back_to_old_group() {
    assert_eq!(
        release_group(&release("unknown", "unknown")),
        ReleaseGroup::Old
    );
}

#[test]
fn latest_and_formal_groups_are_expanded_initially() {
    assert_eq!(
        Vanilla::default().expanded,
        [true, true, false, false, false]
    );
}

#[test]
fn release_date_formats_date_and_time_without_seconds() {
    assert_eq!(
        release_date("2026-12-17T22:36:10+08:00"),
        "2026/12/17 22:36"
    );
}

#[test]
fn invalid_release_date_has_no_display_value() {
    assert!(release_date("invalid").is_empty());
    assert!(release_date("").is_empty());
}
