use super::M;
use launcher_core::install::Release;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReleaseGroup {
    Latest,
    Release,
    Snapshot,
    Old,
    AprilFools,
}

impl ReleaseGroup {
    pub(crate) const ALL: [Self; 5] = [
        Self::Latest,
        Self::Release,
        Self::Snapshot,
        Self::Old,
        Self::AprilFools,
    ];

    pub(crate) fn label(self) -> M {
        match self {
            Self::Latest => M::LatestVersion,
            Self::Release => M::ReleaseGroup,
            Self::Snapshot => M::SnapshotGroup,
            Self::Old => M::OldGroup,
            Self::AprilFools => M::AprilFoolsGroup,
        }
    }
}

fn is_april_fools(id: &str) -> bool {
    id == "1.RV-Pre1" || id == "15w14a" || id.contains("potato") || id.contains("craftmine")
}

pub(crate) fn release_group(release: &Release) -> ReleaseGroup {
    match release.kind.as_str() {
        "release" => ReleaseGroup::Release,
        "snapshot" if is_april_fools(&release.id) => ReleaseGroup::AprilFools,
        "snapshot" => ReleaseGroup::Snapshot,
        "old_beta" | "old_alpha" => ReleaseGroup::Old,
        _ => ReleaseGroup::Old,
    }
}

pub(crate) fn group_indices(versions: &[Release], group: ReleaseGroup) -> Vec<usize> {
    versions
        .iter()
        .enumerate()
        .filter_map(|(index, release)| {
            (if group == ReleaseGroup::Latest {
                index == 0
            } else {
                release_group(release) == group
            })
            .then_some(index)
        })
        .collect()
}

pub(crate) fn release_date(value: &str) -> String {
    use time::{OffsetDateTime, format_description::well_known::Rfc3339};
    let Ok(date) = OffsetDateTime::parse(value, &Rfc3339) else {
        return String::new();
    };
    format!(
        "{:04}/{:02}/{:02} {:02}:{:02}",
        date.year(),
        date.month() as u8,
        date.day(),
        date.hour(),
        date.minute()
    )
}
