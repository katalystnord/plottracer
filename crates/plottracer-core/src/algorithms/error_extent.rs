//! Rust port of `algorithms/errorExtent.ts`: error caps as extents on the datum's own record.
//!
//! A datum and its caps are one tuple of pixels, `[value, upper, lower, left, right]`. Storing the pairing deletes
//! the nearest-datum arbitration rather than improving it: a defect that cannot be expressed cannot come back. The
//! geometric match (`error_bar::match_cap_to_datum`) stays only as the import-boundary rule for files that carry caps
//! as separate series.
//!
//! The error slots are always the last four per group, found from the slot NAMES (never a count, never a stored
//! offset): a Box Plot has five own slots, and a count-based test would read its quartiles as error bars.

use super::error_bar::{role_field, ErrorBarPoint, ErrorRole, RoleField, ERROR_ROLES};

/// The default tuple members: the synthetic 'Value' datum, then one slot per role in Title Case (slot names become
/// column headers).
pub fn error_extent_slots() -> Vec<String> {
    std::iter::once("Value".to_string()).chain(ERROR_ROLES.iter().map(|r| title_case(r.as_str()))).collect()
}

fn title_case(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// JavaScript's `\s` and `String.prototype.trim` whitespace (WhiteSpace plus LineTerminator), which differs from
/// Rust's `char::is_whitespace` (that has U+0085 and lacks U+FEFF).
pub(crate) fn js_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'..='\u{200A}'
            | '\u{2028}' | '\u{2029}' | '\u{202F}' | '\u{205F}' | '\u{3000}' | '\u{FEFF}'
    )
}

pub(crate) fn js_trim(s: &str) -> &str {
    s.trim_matches(js_space)
}

/// How many tuple members sit before the error tail, including the synthetic 'Value' of an XY datum. Not
/// `own_slot_names(..).len()`: that drops the synthetic member and is zero for an XY series.
pub fn own_slot_count<S: AsRef<str>>(slot_names: &[S]) -> usize {
    error_slot_base(slot_names)
}

fn error_slot_base<S: AsRef<str>>(slot_names: &[S]) -> usize {
    slot_names.len() - ERROR_ROLES.len() * error_group_count(slot_names)
}

/// How many role groups the tail carries: one per captured value (a span has two ends, so two groups). Counted from
/// the names; it stops before consuming the last slot, since a tuple needs a member 0 to hang its extents off.
pub fn error_group_count<S: AsRef<str>>(slot_names: &[S]) -> usize {
    let mut groups = 0;
    let mut end = slot_names.len();
    while end >= ERROR_ROLES.len() + 1 {
        let tail = &slot_names[end - ERROR_ROLES.len()..end];
        let is_group = tail.iter().enumerate().all(|(i, name)| {
            let lower = js_trim(name.as_ref()).to_lowercase();
            let last = lower.split(js_space).last().unwrap_or("");
            last == ERROR_ROLES[i].as_str()
        });
        if !is_group {
            break;
        }
        groups += 1;
        end -= ERROR_ROLES.len();
    }
    groups
}

/// Does this slot list end in a full set of error slots? Asked of the names, not the count (see the module note).
pub fn has_error_slots<S: AsRef<str>>(slot_names: &[S]) -> bool {
    error_group_count(slot_names) > 0
}

/// Which tuple slot a role's cap occupies, for the end `value_index` (the TypeScript defaults: the plain XY slots and
/// end 0).
pub fn slot_for_role<S: AsRef<str>>(role: ErrorRole, slot_names: &[S], value_index: usize) -> usize {
    error_slot_base(slot_names) + value_index * ERROR_ROLES.len() + role.index()
}

/// The role (and end) a slot carries, or `None` when the slot is one of the type's own members.
pub fn role_for_slot<S: AsRef<str>>(slot: i64, slot_names: &[S]) -> Option<(ErrorRole, usize)> {
    let offset = slot - error_slot_base(slot_names) as i64;
    if offset < 0 {
        return None;
    }
    let n = ERROR_ROLES.len() as i64;
    let role = ERROR_ROLES[(offset % n) as usize];
    let value_index = (offset / n) as usize;
    if value_index < error_group_count(slot_names) { Some((role, value_index)) } else { None }
}

/// The slots that belong to the graph type, with the error tail removed. An XY scatter with caps is still an XY
/// scatter: the synthetic 'Value' is stripped, so such a type reads back as having no slots (this is the fix for an
/// export that once wrote the x into every column).
pub fn own_slot_names<S: AsRef<str>>(slot_names: &[S]) -> Vec<String> {
    let all: Vec<String> = slot_names.iter().map(|s| s.as_ref().to_string()).collect();
    if !has_error_slots(slot_names) {
        return all;
    }
    let own = &all[..error_slot_base(slot_names)];
    if own.len() == 1 && own[0] == "Value" { Vec::new() } else { own.to_vec() }
}

/// The error tail's slot names ('SD upper', ...); empty for a series carrying no error.
pub fn error_tail_names<S: AsRef<str>>(slot_names: &[S]) -> Vec<String> {
    if has_error_slots(slot_names) {
        slot_names[error_slot_base(slot_names)..].iter().map(|s| s.as_ref().to_string()).collect()
    } else {
        Vec::new()
    }
}

/// The slot names a series takes on when error bars are added: its own members, then one slot per role per group.
///
/// The role slots carry the user's own word ("SD"), which is where the meaning of the error lives; there is no
/// error-kind field and no default. `group_labels` has one label per named value that can carry error (the
/// TypeScript default is `[""]`, a single unlabelled group; a span passes its two ends). `own_slots` defaults to
/// `["Value"]` in the TypeScript.
pub fn error_slot_names<S: AsRef<str>, G: AsRef<str>>(base: &str, own_slots: &[S], group_labels: &[G]) -> Vec<String> {
    let label = js_trim(base);
    let mut out: Vec<String> = own_slots.iter().map(|s| s.as_ref().to_string()).collect();
    for group in group_labels {
        for role in ERROR_ROLES {
            let parts: Vec<&str> =
                [js_trim(group.as_ref()), label, role.as_str()].into_iter().filter(|p| !p.is_empty()).collect();
            out.push(parts.join(" "));
        }
    }
    out
}

/// Read stored tuples into one `ErrorBarPoint` per captured end.
///
/// `point_at` resolves a tuple member (a pixel index) to its data-space position, or `None` when that member was
/// never captured or its pixel is gone. A missing member is omitted, never zeroed (tenet 9); a tuple end with no datum
/// yields nothing. `tuple_index` is written by the loop that skips, so the two cannot disagree; `value_index` is named
/// only when there is more than one end, so a one-value type agrees with the import-boundary record.
pub fn error_bars_from_tuples<S: AsRef<str>>(
    tuples: &[Vec<Option<usize>>],
    point_at: impl Fn(usize) -> Option<(f64, f64)>,
    slot_names: &[S],
) -> Vec<ErrorBarPoint> {
    let mut bars = Vec::new();
    let groups = error_group_count(slot_names);
    let resolve = |tuple: &Vec<Option<usize>>, slot: usize| tuple.get(slot).copied().flatten().and_then(&point_at);
    for (tuple_index, tuple) in tuples.iter().enumerate() {
        for value_index in 0..groups {
            let Some((dx, dy)) = resolve(tuple, value_index) else { continue };
            let mut bar = ErrorBarPoint {
                x: dx,
                y: Some(dy),
                tuple_index: Some(tuple_index),
                value_index: if groups > 1 { Some(value_index) } else { None },
                ..Default::default()
            };
            for role in ERROR_ROLES {
                let Some((cx, cy)) = resolve(tuple, slot_for_role(role, slot_names, value_index)) else { continue };
                let v = if matches!(role, ErrorRole::Upper | ErrorRole::Lower) { cy } else { cx };
                bar.set_field(role_field(role), v);
            }
            bars.push(bar);
        }
    }
    bars
}

/// A datum's error as signed offsets from its own value: the `yerr` form.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ErrorDeltas {
    pub y_upper: Option<f64>,
    pub y_lower: Option<f64>,
    pub x_left: Option<f64>,
    pub x_right: Option<f64>,
}

/// One resolved bar in the delta form. Python wants deltas and R wants absolutes, so both exist; signed by role
/// (upper/right positive). An absent side is omitted, never zero: in the delta form "no bound" and "a bound of size
/// zero" would be the same number, which is why the absolutes are the record and this is a projection.
pub fn deltas_from_bar(bar: &ErrorBarPoint) -> ErrorDeltas {
    let mut out = ErrorDeltas::default();
    if let Some(y) = bar.y {
        out.y_upper = bar.field(RoleField::YUpper).map(|v| v - y);
        out.y_lower = bar.field(RoleField::YLower).map(|v| v - y);
    }
    out.x_left = bar.x_left.map(|v| v - bar.x);
    out.x_right = bar.x_right.map(|v| v - bar.x);
    out
}
