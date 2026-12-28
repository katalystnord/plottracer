//! Rust port of `engine/errorRelation.ts`: the error model's one piece of stored state, a series' relationship to
//! another series.
//!
//! An error series is an ordinary series plus a stored relationship to another series, kept as one key in its own
//! metadata (which the project file already round-trips). The target is a NAME, not an index: an index is not
//! stable across deleting an earlier series, and names are unique. The price is that renames and removals must
//! cascade, which `retarget_error_relations` and `clear_error_relations_to` pay. No error kind (SD/SEM/CI95) is
//! stored: it is in the caption, not the geometry, so the meaning lives in the name the user writes.

use plottracer_core::algorithms::error_bar::ErrorRole;
use plottracer_core::model::dataset::Dataset;
use plottracer_core::model::math_functions::js;
use serde_json::json;

/// A series' declaration that it records error for another series.
#[derive(Debug, Clone, PartialEq)]
pub struct ErrorRelation {
    pub role: ErrorRole,
    /// The `name` of the series this one carries error for.
    pub of: String,
}

const ERROR_RELATION_METADATA_KEY: &str = "errorRelation";

/// The relation `dataset` declares, or None for an ordinary series.
///
/// Validated, not cast: metadata round-trips through files anyone can edit, so a junk role reads as no relation.
/// A self-relation is refused HERE, not only where it is set, because a relation also arrives from a file where no
/// controller runs; a self-relating series would report an error of exactly zero, fabricated certainty.
pub fn get_error_relation(dataset: &Dataset) -> Option<ErrorRelation> {
    let meta = dataset.get_metadata();
    let raw = meta.get(ERROR_RELATION_METADATA_KEY)?.as_object()?;
    let role = ErrorRole::parse(raw.get("role")?.as_str()?)?;
    let of = raw.get("of")?.as_str()?;
    if js::trim(of).is_empty() {
        return None;
    }
    if js::trim(of) == js::trim(&dataset.name) {
        return None;
    }
    Some(ErrorRelation { role, of: of.to_string() })
}

/// Set on a series whose errors were read off a shaded band, so they are drawn as its edges.
pub const ERROR_BAND_METADATA_KEY: &str = "errorBand";

/// Whether the errors of this series are the edges of a band.
pub fn is_band(dataset: &Dataset) -> bool {
    dataset.get_metadata().get(ERROR_BAND_METADATA_KEY).and_then(|v| v.as_bool()) == Some(true)
}

pub fn set_band(dataset: &mut Dataset) {
    let mut meta = dataset.get_metadata();
    meta.insert(ERROR_BAND_METADATA_KEY.into(), json!(true));
    dataset.set_metadata(meta);
}

/// Declare (or, with None, clear) the relation `dataset` carries.
pub fn set_error_relation(dataset: &mut Dataset, relation: Option<&ErrorRelation>) {
    let mut meta = dataset.get_metadata();
    match relation {
        Some(r) => {
            meta.insert(ERROR_RELATION_METADATA_KEY.into(), json!({ "role": r.role.as_str(), "of": r.of }));
        }
        None => {
            meta.remove(ERROR_RELATION_METADATA_KEY);
        }
    }
    dataset.set_metadata(meta);
}

/// True when any series carries error for `name`.
pub fn has_error_series(datasets: &[Dataset], name: &str) -> bool {
    datasets.iter().any(|d| get_error_relation(d).is_some_and(|r| r.of == name))
}

/// Every series carrying error for `name`, as its index in `datasets` with the role it plays (the TypeScript hands
/// back the datasets themselves).
pub fn error_series_for(datasets: &[Dataset], name: &str) -> Vec<(usize, ErrorRole)> {
    datasets
        .iter()
        .enumerate()
        .filter_map(|(i, d)| get_error_relation(d).filter(|r| r.of == name).map(|r| (i, r.role)))
        .collect()
}

/// Follow a rename through every relation pointing at the old name. One class of bug, not three instances: every
/// path that renames a series calls this rather than each remembering the invariant.
pub fn retarget_error_relations(datasets: &mut [Dataset], old_name: &str, new_name: &str) {
    if old_name == new_name {
        return;
    }
    for d in datasets.iter_mut() {
        if let Some(r) = get_error_relation(d) {
            if r.of == old_name {
                set_error_relation(d, Some(&ErrorRelation { role: r.role, of: new_name.to_string() }));
            }
        }
    }
}

/// Drop every relation pointing at a series that is going away. A stale relation would silently re-attach to a
/// later series taking the freed name; the error POINTS stay, as an ordinary series.
pub fn clear_error_relations_to(datasets: &mut [Dataset], removed_name: &str) {
    for d in datasets.iter_mut() {
        if get_error_relation(d).is_some_and(|r| r.of == removed_name) {
            set_error_relation(d, None);
        }
    }
}

/// Which series a cap about to be placed is filed under: the named one, or the ACTIVE series once that name is
/// gone. By name, not index, for the same reason as the stored relation: a delete shifts every later index. One
/// resolver, so where the drag is captured and where the card is drawn cannot disagree.
pub fn resolve_error_target<S: AsRef<str>>(infos: &[(i64, S)], target_name: Option<&str>, active_index: i64) -> i64 {
    let Some(target) = target_name else {
        return active_index;
    };
    infos.iter().find(|(_, n)| n.as_ref() == target).map(|(i, _)| *i).unwrap_or(active_index)
}
