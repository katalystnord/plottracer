//! Rust port of `algorithms/heatmapRead.ts`: the grid, the image and the key, turned into the record.
//!
//! The record is a matrix of values, each row carrying both the bounds AND the center: edges to centers is
//! derivable and centers to edges is not once cells are unequal (matplotlib's `shading='flat'` requires n+1
//! edges), and a centers-only record rebuilt the hardest figure wrong by 0.375 data units.
//!
//! Every cell carries its own evidence, because in a heatmap the color IS the value: `uniformity` (what
//! fraction of the cell is the color read) catches a printed number, an asterisk, a hatch or a border eating the
//! sample, which can sit exactly on the ramp. Still a recording: nothing here drops or repairs a cell.

use super::color_bar::{color_distance, lookup_color, medoid_color, percentile_of_sorted, Point2D, COLOR_NOISE_FLOOR, CONTAMINATION_ALLOWANCE};
use super::color_filter::{js_max, js_min, Rgb};
use super::color_scale::{value_at_position, ColorScale};
use super::sample_pixel::js_round;
use crate::model::heatmap_grid::{cells_of, HeatmapCell};

/// The one thing this needs from calibrated axes: where a data coordinate lands on the image.
pub trait PixelProjector {
    fn data_to_pixel(&self, x: f64, y: f64) -> Point2D;
    /// The way back, when the projector has one. Detection answers in fractions of the plot box, and turning
    /// one into data needs the inverse: interpolating in data is only right on a linear axis. Not needed to
    /// sample, so optional.
    fn pixel_to_data(&self, _x: f64, _y: f64) -> Option<Vec<f64>> {
        None
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ReadHeatmapOptions {
    /// How much of each cell to ignore around its edge, as a fraction (default 0.2). Not cosmetic: an
    /// anti-aliased border blends two neighbors into a color on neither, which would invert to a confident value
    /// the figure never printed.
    pub inset: Option<f64>,
    /// At most this many samples per axis inside a cell (default 7). A cap, not a target.
    pub max_samples_per_axis: Option<f64>,
    /// Override how close a color must be to count as on the key. Normally absent: the key measures its own
    /// tolerance (`lookup_color`); tests pin behavior with it.
    pub tolerance: Option<f64>,
}

const DEFAULT_INSET: f64 = 0.2;
const DEFAULT_MAX_SAMPLES: f64 = 7.0;

/// One cell's reading: where it is, what it is worth, and how much to trust it.
#[derive(Clone, Debug, PartialEq)]
pub struct HeatmapCellReading {
    pub col: usize,
    pub row: usize,
    /// Bounds in data coordinates, straight from the grid.
    pub x_min: f64,
    pub x_max: f64,
    pub y_min: f64,
    pub y_max: f64,
    /// The center of the DRAWN cell in data coordinates: the pixel midpoint mapped back, not the mean of the
    /// bounds. They agree on a linear axis; on a log axis the middle of the ink is the geometric center.
    pub x_centre: f64,
    pub y_centre: f64,
    /// The color actually sampled, so a user can check the reading by eye.
    pub rgb: Rgb,
    /// What the cell is worth on the color axis, or None when not measurable (not on the range, or on it in
    /// more than one place). One number, like every other axis; never reported as zero.
    pub value: Option<f64>,
    /// The fraction of the sampled pixels within the noise floor of the color read: 1 for a flat cell, lower
    /// for a cell carrying a label or a hatch, or for a smooth field (where it is not a fault).
    pub uniformity: f64,
    /// How many pixels were sampled; zero means the cell is off-image.
    pub samples: usize,
}

/// Read every cell of the grid. None only when the grid itself is unusable (a caller never gets a partial
/// matrix, because one missing its edge cells looks complete).
#[allow(clippy::too_many_arguments)]
pub fn read_heatmap(
    src: &[u8],
    width: usize,
    height: usize,
    axes: &dyn PixelProjector,
    x_dividers: &[f64],
    y_dividers: &[f64],
    scale: &ColorScale,
    options: &ReadHeatmapOptions,
) -> Option<Vec<HeatmapCellReading>> {
    let cells = cells_of(x_dividers, y_dividers)?;
    let inset = clamp_inset(options.inset.unwrap_or(DEFAULT_INSET));
    let max_per_axis = js_max(1.0, js_round(options.max_samples_per_axis.unwrap_or(DEFAULT_MAX_SAMPLES)));
    Some(cells.iter().map(|cell| read_cell(src, width, height, axes, cell, scale, inset, max_per_axis, options.tolerance)).collect())
}

/// Half the cell at most: an inset of 0.5 or more leaves nothing to sample.
fn clamp_inset(inset: f64) -> f64 {
    if !inset.is_finite() || inset < 0.0 {
        return 0.0;
    }
    js_min(inset, 0.45)
}

#[allow(clippy::too_many_arguments)]
fn read_cell(
    src: &[u8],
    width: usize,
    height: usize,
    axes: &dyn PixelProjector,
    cell: &HeatmapCell,
    scale: &ColorScale,
    inset: f64,
    max_per_axis: f64,
    tolerance: Option<f64>,
) -> HeatmapCellReading {
    // From the axes rather than assumed axis-aligned: a scanned figure is rotated.
    let corners = [
        axes.data_to_pixel(cell.x_min, cell.y_min),
        axes.data_to_pixel(cell.x_max, cell.y_min),
        axes.data_to_pixel(cell.x_min, cell.y_max),
        axes.data_to_pixel(cell.x_max, cell.y_max),
    ];
    let mut window: Vec<Rgb> = Vec::new();
    // A lattice in the cell's own interior, projected, so a rotated or log cell is sampled across itself.
    // Known limitation, deliberately left (David's call): a REGULAR lattice can alias with a regular hatch; the
    // fix when it is time is an incommensurate lattice, not a denser one.
    let mut i = 0.0;
    while i < max_per_axis {
        let mut j = 0.0;
        while j < max_per_axis {
            let u = lerp_fraction(i, max_per_axis, inset);
            let v = lerp_fraction(j, max_per_axis, inset);
            j += 1.0;
            let p = bilinear(&corners, u, v);
            let (x, y) = (js_round(p.x), js_round(p.y));
            if !(x >= 0.0 && y >= 0.0 && x < width as f64 && y < height as f64) {
                continue;
            }
            let idx = (y as usize * width + x as usize) * 4;
            if src[idx + 3] == 0 {
                continue;
            }
            window.push([src[idx] as f64, src[idx + 1] as f64, src[idx + 2] as f64]);
        }
        i += 1.0;
    }

    let (x_centre, y_centre) = centre_in_data(axes, cell);
    let mut reading = HeatmapCellReading {
        col: cell.col,
        row: cell.row,
        x_min: cell.x_min,
        x_max: cell.x_max,
        y_min: cell.y_min,
        y_max: cell.y_max,
        x_centre,
        y_centre,
        rgb: [0.0, 0.0, 0.0],
        value: None,
        uniformity: 0.0,
        samples: window.len(),
    };
    let Some(rgb) = medoid_color(&window) else { return reading };

    // Uniformity against the color read, within the noise floor.
    let matching = window.iter().filter(|&&c| color_distance(c, rgb) <= COLOR_NOISE_FLOOR).count();
    // The cell's own spread, by the same statistic the key uses on its band: a label or hatch is a minority of
    // the lattice, as a border is of the band.
    let mut spread: Vec<f64> = window.iter().map(|&c| color_distance(c, rgb)).collect();
    spread.sort_by(|a, b| a.total_cmp(b));
    let cell_noise = percentile_of_sorted(&spread, 1.0 - CONTAMINATION_ALLOWANCE);
    // A lookup, then the axis: where on the range, then what that position is worth.
    let t = lookup_color(&scale.strip.samples, rgb, tolerance.unwrap_or(cell_noise));
    reading.rgb = rgb;
    reading.value = t.and_then(|t| value_at_position(scale, t));
    reading.uniformity = matching as f64 / window.len() as f64;
    reading
}

/// The center as a data coordinate: the pixel midpoint of each edge, found back through the projection.
fn centre_in_data(axes: &dyn PixelProjector, cell: &HeatmapCell) -> (f64, f64) {
    (
        midpoint_on_axis(|v| axes.data_to_pixel(v, cell.y_min), cell.x_min, cell.x_max),
        midpoint_on_axis(|v| axes.data_to_pixel(cell.x_min, v), cell.y_min, cell.y_max),
    )
}

/// The data value whose PIXEL is halfway between the two bounds' pixels, by bisection on the projection (a
/// black box: linear, log or rotated). 40 halvings go below single precision. Falls back to the arithmetic
/// midpoint when the projection is unusable (a non-finite pixel, or both bounds on one pixel).
fn midpoint_on_axis(project: impl Fn(f64) -> Point2D, lo: f64, hi: f64) -> f64 {
    let (p_lo, p_hi) = (project(lo), project(hi));
    if !finite(p_lo) || !finite(p_hi) {
        return (lo + hi) / 2.0;
    }
    let (dx, dy) = (p_hi.x - p_lo.x, p_hi.y - p_lo.y);
    let len_sq = dx * dx + dy * dy;
    if len_sq == 0.0 {
        return (lo + hi) / 2.0;
    }
    let (mut a, mut b) = (lo, hi);
    for _ in 0..40 {
        let mid = (a + b) / 2.0;
        let p = project(mid);
        if !finite(p) {
            return (lo + hi) / 2.0;
        }
        let f = ((p.x - p_lo.x) * dx + (p.y - p_lo.y) * dy) / len_sq;
        if f < 0.5 {
            a = mid;
        } else {
            b = mid;
        }
    }
    (a + b) / 2.0
}

fn finite(p: Point2D) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

/// The i-th of `n` sample positions across a cell, inset from both edges; a single sample sits at the center.
fn lerp_fraction(i: f64, n: f64, inset: f64) -> f64 {
    if n == 1.0 {
        return 0.5;
    }
    inset + ((1.0 - 2.0 * inset) * i) / (n - 1.0)
}

/// A point inside the cell, from its four projected corners.
fn bilinear(c: &[Point2D; 4], u: f64, v: f64) -> Point2D {
    let top = Point2D { x: c[0].x + (c[1].x - c[0].x) * u, y: c[0].y + (c[1].y - c[0].y) * u };
    let bottom = Point2D { x: c[2].x + (c[3].x - c[2].x) * u, y: c[2].y + (c[3].y - c[2].y) * u };
    Point2D { x: top.x + (bottom.x - top.x) * v, y: top.y + (bottom.y - top.y) * v }
}
