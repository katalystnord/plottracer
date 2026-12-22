//! Rust port of `core/exportPrecision.ts`: principled export precision. Each value is rounded to the figure's
//! OWN resolution, about half a pixel in data units, instead of a fixed number of decimals.
//!
//! Why: a fixed 2-decimal round assumed every axis lives around O(1-100) and silently zeroed real data on small,
//! log or sub-unit axes (`0.0012` exported as `0`). A value read off the figure is known to within about one
//! pixel, so it is rounded to the data-space size of a pixel THERE, computed from the axis's own `pixel_to_data`
//! gradient: exact for linear axes, correctly local for log and other nonlinear ones. `PrecisionMode::Full` skips
//! rounding for a user who wants every digit.

use super::math_functions::js;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrecisionMode {
    Auto,
    Full,
}

/// What resolution needs of an axes: read data from a pixel.
pub trait PixelReadableAxes {
    fn pixel_to_data(&self, px: f64, py: f64) -> Vec<f64>;
}

/// What the data-space rounder needs additionally: project a value back to a pixel. Real on XY, Image, Bar and
/// Spider; a stub returning (0, 0) on the others, which is harmless here because the type-specific exporters that
/// use this are histogram and error bars (XY) and box plots (Bar, linear, so its resolution is constant).
pub trait DataMappableAxes: PixelReadableAxes {
    fn data_to_pixel(&self, x: f64, y: f64) -> (f64, f64);
}

/// Half-pixel resolution, in data units, for each dimension of `pixel_to_data` at pixel (px, py): half the
/// magnitude of the per-pixel data gradient (forward difference in px and py).
pub fn half_pixel_resolution<A: PixelReadableAxes + ?Sized>(axes: &A, px: f64, py: f64) -> Vec<f64> {
    let v0 = axes.pixel_to_data(px, py);
    let vx = axes.pixel_to_data(px + 1.0, py);
    let vy = axes.pixel_to_data(px, py + 1.0);
    v0.iter()
        .enumerate()
        .map(|(i, &a)| {
            let dpx = vx.get(i).copied().unwrap_or(f64::NAN) - a;
            let dpy = vy.get(i).copied().unwrap_or(f64::NAN) - a;
            0.5 * js::hypot(dpx, dpy)
        })
        .collect()
}

/// Round `v` so its last kept digit sits at the resolution `half_step`. If the resolution cannot be determined
/// (non-finite, or <= 0 from a degenerate calibration), `v` is returned UNCHANGED: full precision, never coerced
/// toward zero. `ceil` on the decimal count errs toward keeping a digit.
pub fn round_to_resolution(v: f64, half_step: f64) -> f64 {
    if !v.is_finite() {
        return v;
    }
    if !half_step.is_finite() || half_step <= 0.0 {
        return v;
    }
    let decimals = (-half_step.log10()).ceil().max(0.0).min(12.0);
    let f = 10f64.powi(decimals as i32);
    js::round(v * f) / f
}

/// Resolution per dimension AT a data point (maps data to pixel first). For the type-specific exports, which hold
/// values, not pixels.
pub fn resolution_at_data<A: DataMappableAxes + ?Sized>(axes: &A, coords: &[f64]) -> Vec<f64> {
    let (x, y) = axes.data_to_pixel(coords.first().copied().unwrap_or(0.0), coords.get(1).copied().unwrap_or(0.0));
    half_pixel_resolution(axes, x, y)
}

/// A rounding helper bound to an axes and a mode, for the type-specific exports (histogram, box plot, error bars)
/// that do not flow through a pixel reading.
#[derive(Clone, Copy)]
pub enum ValueRounder<'a> {
    /// The identity rounder: every value unchanged (full precision).
    Full,
    Auto(&'a dyn DataMappableAxes),
}

/// The identity rounder, as `FULL_PRECISION_ROUNDER` in the TypeScript.
pub const FULL_PRECISION_ROUNDER: ValueRounder<'static> = ValueRounder::Full;

impl ValueRounder<'_> {
    /// Round `coords[dim]` to that dimension's resolution at this data point (NaN for a missing dimension).
    pub fn at(&self, coords: &[f64], dim: usize) -> f64 {
        self.scalar_at(coords.get(dim).copied().unwrap_or(f64::NAN), coords, dim)
    }

    /// Round an arbitrary scalar (a derived +/- delta, say) using dimension `dim`'s resolution at `coords`.
    pub fn scalar_at(&self, value: f64, coords: &[f64], dim: usize) -> f64 {
        match self {
            ValueRounder::Full => value,
            ValueRounder::Auto(axes) => {
                round_to_resolution(value, resolution_at_data(*axes, coords).get(dim).copied().unwrap_or(f64::NAN))
            }
        }
    }
}

pub fn make_rounder(axes: &dyn DataMappableAxes, mode: PrecisionMode) -> ValueRounder<'_> {
    match mode {
        PrecisionMode::Full => ValueRounder::Full,
        PrecisionMode::Auto => ValueRounder::Auto(axes),
    }
}
