//! Rust port of `engine/colourMeasure.ts`: what a color measurement reports, an instrument on every graph type,
//! not a heatmap feature.
//!
//! A color reads as a COLOR always, and as a VALUE wherever a key is calibrated: the ruler's rule (pixels until a
//! scale exists) one dimension over. It answers with the same lookup the heatmap uses, so it is a second opinion
//! rather than a second guess; it is stricter on a degraded figure because one clicked pixel has no spread of its
//! own to offer. Formatting stays in the UI.

use plottracer_core::algorithms::color_bands::{band_at, band_of_color, middle_of};
use plottracer_core::algorithms::color_bar::lookup_color;
use plottracer_core::algorithms::color_filter::Rgb;
use plottracer_core::algorithms::color_scale::{check_color_scale, value_at_position, ColorScale};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColourMeasureReading {
    /// What was measured; never absent.
    pub rgb: Rgb,
    /// What the calibrated color axis says this color is worth: None with no calibrated axis, or one this color
    /// is not on. `calibrated` separates the two silences, which must not read the same.
    pub value: Option<f64>,
    /// The two values it lies between, on a key drawn in bands.
    pub range: Option<(f64, f64)>,
    /// A color axis is calibrated on this figure.
    pub calibrated: bool,
}

/// The reading of `rgb`, against `scale` when one is given. A key that cannot be read is not a calibrated axis.
pub fn colour_measure_reading(rgb: Rgb, scale: Option<&ColorScale>) -> ColourMeasureReading {
    let Some(scale) = scale.filter(|s| check_color_scale(s).is_none()) else {
        return ColourMeasureReading { rgb, value: None, range: None, calibrated: false };
    };
    if let Some(edges) = &scale.edges {
        return ColourMeasureReading { rgb, value: None, range: band_of_color(edges, rgb).and_then(|i| band_at(edges, middle_of(edges, i))).map(|b| b.1), calibrated: true };
    }
    let value = lookup_color(&scale.strip.samples, rgb, 0.0).and_then(|t| value_at_position(scale, t));
    ColourMeasureReading { rgb, value, range: None, calibrated: true }
}
