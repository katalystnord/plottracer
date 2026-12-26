//! Rust port of `algorithms/errorBar.ts`: error-bar geometry in data space.
//!
//! The record is absolute, not deltas: `{x, y, yUpper, yLower, ...}` is what the structured export has always
//! emitted and what the user actually clicked, so an asymmetric bar survives without the reader having to know which
//! delta convention applies. Deltas are derived on demand (`error_extent::deltas_from_bar`).

/// One captured point of an error bar, in data space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ErrorBarCorner {
    pub x: f64,
    pub y: f64,
}

/// One error bar: the center value plus the absolute positions of its whiskers.
///
/// Every field beyond `x` is optional: a tuple is half-built between clicks, and a real figure may carry only an
/// upper bound. `None` means "not captured", never zero.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ErrorBarPoint {
    pub x: f64,
    pub y: Option<f64>,
    pub y_upper: Option<f64>,
    pub y_lower: Option<f64>,
    pub x_left: Option<f64>,
    pub x_right: Option<f64>,
    /// Which tuple of its series this bar came from; present only on the stored pairing
    /// (`error_extent::error_bars_from_tuples`). The resolved list is compacted and a tuple table's rows are not, so
    /// without it one tuple with an empty first slot shifts every later row's error by one.
    pub tuple_index: Option<usize>,
    /// Which captured end of that tuple this bar hangs off (0 or 1 for a span). The own slot is the stable identity:
    /// a span's Min/Max are its corners sorted, and sorting is not an identity.
    pub value_index: Option<usize>,
}

/// Which side of its datum an error series records.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ErrorRole {
    Upper,
    Lower,
    Left,
    Right,
}

pub const ERROR_ROLES: [ErrorRole; 4] = [ErrorRole::Upper, ErrorRole::Lower, ErrorRole::Left, ErrorRole::Right];

impl ErrorRole {
    /// The TypeScript's string for the role.
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorRole::Upper => "upper",
            ErrorRole::Lower => "lower",
            ErrorRole::Left => "left",
            ErrorRole::Right => "right",
        }
    }

    pub fn parse(s: &str) -> Option<ErrorRole> {
        match s {
            "upper" => Some(ErrorRole::Upper),
            "lower" => Some(ErrorRole::Lower),
            "left" => Some(ErrorRole::Left),
            "right" => Some(ErrorRole::Right),
            _ => None,
        }
    }

    /// Position in `ERROR_ROLES`.
    pub fn index(self) -> usize {
        match self {
            ErrorRole::Upper => 0,
            ErrorRole::Lower => 1,
            ErrorRole::Left => 2,
            ErrorRole::Right => 3,
        }
    }
}

/// The `ErrorBarPoint` field each role writes (`ROLE_FIELD`). One mapping, shared, so copies cannot drift.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RoleField {
    YUpper,
    YLower,
    XLeft,
    XRight,
}

impl RoleField {
    /// The TypeScript's field name.
    pub fn as_str(self) -> &'static str {
        match self {
            RoleField::YUpper => "yUpper",
            RoleField::YLower => "yLower",
            RoleField::XLeft => "xLeft",
            RoleField::XRight => "xRight",
        }
    }
    fn index(self) -> usize {
        match self {
            RoleField::YUpper => 0,
            RoleField::YLower => 1,
            RoleField::XLeft => 2,
            RoleField::XRight => 3,
        }
    }
}

pub fn role_field(role: ErrorRole) -> RoleField {
    match role {
        ErrorRole::Upper => RoleField::YUpper,
        ErrorRole::Lower => RoleField::YLower,
        ErrorRole::Left => RoleField::XLeft,
        ErrorRole::Right => RoleField::XRight,
    }
}

impl ErrorBarPoint {
    pub fn field(&self, f: RoleField) -> Option<f64> {
        match f {
            RoleField::YUpper => self.y_upper,
            RoleField::YLower => self.y_lower,
            RoleField::XLeft => self.x_left,
            RoleField::XRight => self.x_right,
        }
    }
    pub fn set_field(&mut self, f: RoleField, v: f64) {
        match f {
            RoleField::YUpper => self.y_upper = Some(v),
            RoleField::YLower => self.y_lower = Some(v),
            RoleField::XLeft => self.x_left = Some(v),
            RoleField::XRight => self.x_right = Some(v),
        }
    }
}

/// The axis a role's cap is matched on: its invariant axis. An upper/lower cap shares its datum's x; a left/right
/// cap shares its y, so matching it by x would compare the very quantity the cap exists to displace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MatchAxis {
    X,
    Y,
}

fn role_match_axis(role: ErrorRole) -> MatchAxis {
    match role {
        ErrorRole::Upper | ErrorRole::Lower => MatchAxis::X,
        ErrorRole::Left | ErrorRole::Right => MatchAxis::Y,
    }
}

fn along(c: &ErrorBarCorner, axis: MatchAxis) -> f64 {
    match axis {
        MatchAxis::X => c.x,
        MatchAxis::Y => c.y,
    }
}

/// One error series resolved against its target: its role and the caps the user placed, in data space.
#[derive(Clone, Debug, PartialEq)]
pub struct ErrorCapSeries {
    pub role: ErrorRole,
    pub caps: Vec<ErrorBarCorner>,
}

/// Which datum a cap belongs to, in one place, because the rendering must ask the same question the record does (a
/// glyph computed differently from the record is no check on it). `None` (the TypeScript's -1) when there is
/// nothing to match against.
pub fn match_cap_to_datum(data: &[ErrorBarCorner], cap: &ErrorBarCorner, role: ErrorRole) -> Option<usize> {
    nearest_index(data, cap, role_match_axis(role))
}

fn nearest_index(data: &[ErrorBarCorner], cap: &ErrorBarCorner, axis: MatchAxis) -> Option<usize> {
    let mut best = None;
    let mut best_distance = f64::INFINITY;
    for (i, d) in data.iter().enumerate() {
        let distance = (along(d, axis) - along(cap, axis)).abs();
        if distance < best_distance {
            best_distance = distance;
            best = Some(i);
        }
    }
    best
}

/// Resolve related error series down to per-datum error bars (the import-boundary pairing).
///
/// Each cap claims its nearest datum, not the reverse, so four caps make four whiskers and the rest of a dense curve
/// carries none. No distance threshold: a cap far from any datum still resolves and draws a visibly wrong whisker,
/// which is the check. Two caps claiming one datum's field: the nearer wins (keyed by field across all series, so the
/// result does not depend on series order); the loser is dropped, never averaged.
pub fn resolve_error_bars(data: &[ErrorBarCorner], series: &[ErrorCapSeries]) -> Vec<ErrorBarPoint> {
    let mut bars: Vec<ErrorBarPoint> =
        data.iter().map(|d| ErrorBarPoint { x: d.x, y: Some(d.y), ..Default::default() }).collect();
    if data.is_empty() {
        return bars;
    }
    let mut claimed: [Option<Vec<f64>>; 4] = [None, None, None, None];
    for s in series {
        let axis = role_match_axis(s.role);
        let field = role_field(s.role);
        let claimed_distance = claimed[field.index()].get_or_insert_with(|| vec![f64::INFINITY; data.len()]);
        for cap in &s.caps {
            let Some(index) = nearest_index(data, cap, axis) else { continue };
            let distance = (along(&data[index], axis) - along(cap, axis)).abs();
            if distance >= claimed_distance[index] {
                continue;
            }
            claimed_distance[index] = distance;
            bars[index].set_field(field, if axis == MatchAxis::X { cap.y } else { cap.x });
        }
    }
    bars
}
