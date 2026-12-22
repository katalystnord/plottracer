//! Rust port of `core/displayPrecision.ts`: what a number LOOKS LIKE on screen, rounded to the figure's own
//! resolution (about half a pixel in data units), the same way the export rounds it.
//!
//! The point is the two surfaces agreeing: a panel and a file reporting the same reading differently is the
//! defect. So each table rounds by the same route its export section does.
//!
//! It must never reach an editor: a value editor is seeded from the whole number, because committing it is what
//! moves the datum (a rounded display fed back into an editor once turned `0.00042` into `0` on a log axis). The
//! model keeps raw values; only the render rounds.
//!
//! Two routes, because the exports have two. A flat row knows the pixel it was read at, which is exact on every
//! axes class (`at_pixel`). A tuple or bin holds only values, so it maps data back to a pixel first (`at_data`);
//! prefer `at_pixel` wherever the pixel is in hand, since `data_to_pixel` is a stub on five of the nine axes
//! classes. The data route is sound for the linear bar family and wrong for a spider, whose spokes each carry
//! their own scale.

use super::export_precision::{half_pixel_resolution, make_rounder, round_to_resolution, DataMappableAxes, PrecisionMode};

/// How a panel turns a measured number into the number it shows: bound to the calibrated axes, or a pass-through
/// when there are none. Uncalibrated is not an error here: before calibration there is nothing to take a
/// resolution from, and the honest answer is the number unchanged.
#[derive(Clone, Copy)]
pub struct DisplayRounder<'a> {
    axes: Option<&'a dyn DataMappableAxes>,
}

pub fn make_display_rounder(axes: Option<&dyn DataMappableAxes>) -> DisplayRounder<'_> {
    DisplayRounder { axes }
}

impl DisplayRounder<'_> {
    /// Round `coords[dim]` to the resolution at the pixel it was read from (NaN for a missing dimension).
    pub fn at_pixel(&self, px: f64, py: f64, coords: &[f64], dim: usize) -> f64 {
        self.scalar_at_pixel(coords.get(dim).copied().unwrap_or(f64::NAN), px, py, dim)
    }

    /// Round an arbitrary scalar (a cap position, a delta) at that same pixel.
    pub fn scalar_at_pixel(&self, value: f64, px: f64, py: f64, dim: usize) -> f64 {
        match self.axes {
            None => value,
            Some(axes) => round_to_resolution(value, half_pixel_resolution(axes, px, py).get(dim).copied().unwrap_or(f64::NAN)),
        }
    }

    /// Round `coords[dim]` with only the values in hand.
    pub fn at_data(&self, coords: &[f64], dim: usize) -> f64 {
        match self.axes {
            None => coords.get(dim).copied().unwrap_or(f64::NAN),
            Some(axes) => make_rounder(axes, PrecisionMode::Auto).at(coords, dim),
        }
    }

    /// Round an arbitrary scalar with only the values in hand.
    pub fn scalar_at_data(&self, value: f64, coords: &[f64], dim: usize) -> f64 {
        match self.axes {
            None => value,
            Some(axes) => make_rounder(axes, PrecisionMode::Auto).scalar_at(value, coords, dim),
        }
    }
}
