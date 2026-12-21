//! Rust port of `algorithms/errorCapture.ts`: the pure half of the error-cap drag gesture.
//!
//! The drag is the link: press on a datum, drag to where the figure draws the cap, release. The mirrored opposite cap
//! is a starting position, not a claim; nothing enforces symmetry and nothing downstream assumes it.
//!
//! This works in pixel space on purpose: an error point is a pixel read back through `pixelToData` like any other,
//! and reflecting a pixel needs nothing from the axes, so capture works on every graph type.

use super::error_bar::ErrorRole;

/// `Math.hypot` as V8 computes it (normalized by the largest magnitude, Kahan-summed), so distances agree with the
/// TypeScript to the last bit; libm's `hypot` can differ by an ulp, which matters at a threshold.
pub(crate) fn js_hypot(values: &[f64]) -> f64 {
    let mut max = 0.0f64;
    let mut nan = false;
    for &v in values {
        if v.is_nan() {
            nan = true;
        } else if v.abs() > max {
            max = v.abs();
        }
    }
    if max == f64::INFINITY {
        return f64::INFINITY;
    }
    if nan {
        return f64::NAN;
    }
    if max == 0.0 {
        return 0.0;
    }
    let (mut sum, mut compensation) = (0.0f64, 0.0f64);
    for &v in values {
        let n = if v.is_nan() { 0.0 } else { v.abs() / max };
        let summand = n * n - compensation;
        let preliminary = sum + summand;
        compensation = (preliminary - sum) - summand;
        sum = preliminary;
    }
    sum.sqrt() * max
}

/// A point in image-pixel space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point2D {
    pub x: f64,
    pub y: f64,
}

/// Which role a drag from `datum` to `cap` records, read off the drag's dominant component on screen (image y grows
/// downward, so "up" is a smaller y). A diagonal resolves to its larger component; a tie goes vertical.
/// `None` for no movement.
pub fn role_from_drag(datum: Point2D, cap: Point2D) -> Option<ErrorRole> {
    let dx = cap.x - datum.x;
    let dy = cap.y - datum.y;
    if dx == 0.0 && dy == 0.0 {
        return None;
    }
    if dy.abs() >= dx.abs() {
        return Some(if dy < 0.0 { ErrorRole::Upper } else { ErrorRole::Lower });
    }
    Some(if dx > 0.0 { ErrorRole::Right } else { ErrorRole::Left })
}

/// The role the mirrored cap plays.
pub fn opposite_role(role: ErrorRole) -> ErrorRole {
    match role {
        ErrorRole::Upper => ErrorRole::Lower,
        ErrorRole::Lower => ErrorRole::Upper,
        ErrorRole::Left => ErrorRole::Right,
        ErrorRole::Right => ErrorRole::Left,
    }
}

/// The slice of a calibrated axes the constraint needs. `pixel_to_data` returns one value for a 1-D axes (Bar) and
/// two for a 2-D one, as the TypeScript's arrays do.
pub trait DataPixelMapping {
    fn pixel_to_data(&self, x: f64, y: f64) -> Vec<f64>;
    fn data_to_pixel(&self, x: f64, y: f64) -> Point2D;
}

/// A unit vector in pixel space along which a cap of `role` may move, or `None` when the axes cannot say (which means
/// no constraint, never a disabled tool).
///
/// A figure draws an error bar through its datum, so pinning the cap to that line records what the figure shows. The
/// direction is measured by stepping the datum's value along the role's axis, because a rotated calibration, a polar
/// radius or a ternary composition axis does not run straight up the screen. A stub `dataToPixel` steps nowhere and
/// yields `None`. A 1-D axes (Bar, Box Plot, Histogram, categorical Line) is constrained too: every role aligns to
/// its one value axis.
pub fn cap_free_direction(axes: &dyn DataPixelMapping, datum: Point2D, role: ErrorRole) -> Option<Point2D> {
    let d = axes.pixel_to_data(datum.x, datum.y);
    let dx = *d.first()?;
    if !dx.is_finite() {
        return None;
    }
    let dy = d.get(1).copied();
    match dy {
        Some(dy) if dy.is_finite() => {
            let along_y = free_axis_for(role) == 'y';
            // stepped relative to the datum's own magnitude, so the probe stays in range on a log axis
            let base = if along_y { dy } else { dx };
            let step = (base.abs() * 0.01).max(1e-6);
            let stepped = if along_y { axes.data_to_pixel(dx, dy + step) } else { axes.data_to_pixel(dx + step, dy) };
            let here = axes.data_to_pixel(dx, dy);
            unit_between(here, stepped)
        }
        _ => {
            let step = (dx.abs() * 0.01).max(1e-6);
            unit_between(axes.data_to_pixel(dx, 0.0), axes.data_to_pixel(dx + step, 0.0))
        }
    }
}

fn unit_between(here: Point2D, stepped: Point2D) -> Option<Point2D> {
    if ![stepped.x, stepped.y, here.x, here.y].iter().all(|v| v.is_finite()) {
        return None;
    }
    let vx = stepped.x - here.x;
    let vy = stepped.y - here.y;
    let length = js_hypot(&[vx, vy]);
    if length < 1e-9 {
        return None;
    }
    Some(Point2D { x: vx / length, y: vy / length })
}

/// The value axis a cap of this role moves along: 'y' for upper/lower, 'x' for left/right.
pub fn free_axis_for(role: ErrorRole) -> char {
    if matches!(role, ErrorRole::Upper | ErrorRole::Lower) { 'y' } else { 'x' }
}

/// `cap` projected onto the line through `datum` along `direction`; untouched when there is no direction.
pub fn constrain_cap(datum: Point2D, cap: Point2D, direction: Option<Point2D>) -> Point2D {
    let Some(dir) = direction else { return cap };
    let vx = cap.x - datum.x;
    let vy = cap.y - datum.y;
    let t = vx * dir.x + vy * dir.y;
    Point2D { x: datum.x + dir.x * t, y: datum.y + dir.y * t }
}

/// The cap opposite `cap`, reflected through `datum`. A point reflection maps the line through the datum onto itself,
/// so a constrained cap's mirror is constrained too.
pub fn mirror_cap(datum: Point2D, cap: Point2D) -> Point2D {
    Point2D { x: 2.0 * datum.x - cap.x, y: 2.0 * datum.y - cap.y }
}

/// The nearest of `candidates` to `pixel` (its index and position), or `None` past `max_distance`. Snaps a drag's
/// start onto a real datum; the cap end is never snapped, it is the measurement. `skip` passes over indices (a
/// predicate, so the index stays the answer).
pub fn nearest_pixel(
    candidates: &[Point2D],
    pixel: Point2D,
    max_distance: f64,
    skip: Option<&dyn Fn(usize) -> bool>,
) -> Option<(usize, Point2D)> {
    let mut best_index: Option<usize> = None;
    let mut best_distance = f64::INFINITY;
    for (i, c) in candidates.iter().enumerate() {
        if skip.is_some_and(|s| s(i)) {
            continue;
        }
        let distance = js_hypot(&[c.x - pixel.x, c.y - pixel.y]);
        if distance < best_distance {
            best_distance = distance;
            best_index = Some(i);
        }
    }
    let i = best_index?;
    if best_distance > max_distance {
        return None;
    }
    Some((i, candidates[i]))
}

/// The series name for one side of a mirrored pair: "SD" and upper make "SD upper". The name is the only place the
/// error's meaning lives; no error kind is recorded.
pub fn error_series_name(base: &str, role: ErrorRole) -> String {
    format!("{} {}", super::error_extent::js_trim(base), role.as_str())
}

/// The inverse of `error_series_name`: "SD upper" with upper gives "SD". A name off the convention yields itself
/// whole, so it pairs with nothing rather than mis-pairing.
pub fn error_series_base(name: &str, role: ErrorRole) -> String {
    let trimmed = super::error_extent::js_trim(name);
    let suffix = format!(" {}", role.as_str());
    match trimmed.strip_suffix(&suffix) {
        Some(rest) => super::error_extent::js_trim(rest).to_string(),
        None => trimmed.to_string(),
    }
}
