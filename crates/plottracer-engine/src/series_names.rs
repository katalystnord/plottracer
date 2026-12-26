//! Rust port of `engine/seriesNames.ts`: series-name validation and disambiguation.
//!
//! Series names are not cosmetic: the error model relates one series to another BY NAME, so a duplicate is an
//! ambiguous relationship. Comparison is exact after trimming and deliberately not case-insensitive: "SD" and
//! "sd" are distinct column headers. The refusals live here, beside the model, not in a caller.

use plottracer_core::model::math_functions::js;

/// A series name is a CSV column header, and a blank header is unreadable output.
pub const EMPTY_NAME_ERROR: &str = "A series needs a name.";

/// Why `name` cannot be used, or None. `other_names` must exclude the series being named.
pub fn dataset_name_error<S: AsRef<str>>(name: &str, other_names: &[S]) -> Option<String> {
    let trimmed = js::trim(name);
    if trimmed.is_empty() {
        return Some(EMPTY_NAME_ERROR.into());
    }
    if other_names.iter().any(|o| js::trim(o.as_ref()) == trimmed) {
        return Some(format!("A series called \"{trimmed}\" already exists."));
    }
    None
}

/// `desired`, or the first free `desired (2)`, `desired (3)`... For names nobody typed (the auto-namer, a loaded
/// project that predates the guard); a typed name is refused instead, never silently substituted.
pub fn unique_dataset_name<S: AsRef<str>>(desired: &str, other_names: &[S]) -> String {
    let t = js::trim(desired);
    let base = if t.is_empty() { "Series" } else { t };
    let taken = |c: &str| other_names.iter().any(|o| js::trim(o.as_ref()) == c);
    if !taken(base) {
        return base.to_string();
    }
    let mut suffix = 2u64;
    while taken(&format!("{base} ({suffix})")) {
        suffix += 1;
    }
    format!("{base} ({suffix})")
}

/// Rename as few of `names` as it takes to make them all unique and non-empty, keeping order and each first
/// occurrence. For the load path: older files can hold duplicates, and refusing to open them is not honest.
pub fn dedupe_dataset_names<S: AsRef<str>>(names: &[S]) -> Vec<String> {
    let mut settled: Vec<String> = Vec::with_capacity(names.len());
    for name in names {
        let t = js::trim(name.as_ref());
        let next = unique_dataset_name(if t.is_empty() { "Series" } else { t }, &settled);
        settled.push(next);
    }
    settled
}
