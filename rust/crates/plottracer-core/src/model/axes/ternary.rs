//! Rust port of `core/axes/ternary.ts`: ternary diagram axes. The three corners are clicked and a pixel reads as
//! its barycentric coordinates in that triangle, whatever its shape, as fractions summing to 1 or percentages
//! summing to 100. Names typed with the corner clicks become the column labels.

use super::axes_shared::{copy_metadata, to_pixel};
use super::types::{Axes, AxesMetadata, PixelReadableAxes};
use crate::model::calibration::{CalValue, Calibration};
use crate::model::export_precision::DataMappableAxes;
use crate::model::math_functions::js;

const DEFAULT_NAMES: [&str; 3] = ["A", "B", "C"];

#[derive(Debug, Clone, Copy, Default)]
struct Corner {
    x: f64,
    y: f64,
}

#[derive(Debug, Clone, Copy, Default)]
struct Fit {
    calibrated: bool,
    a: Corner,
    /// B - A
    ab: Corner,
    /// C - A
    ac: Corner,
    /// (B - A) x (C - A)
    det: f64,
}

fn cross(u: Corner, v: Corner) -> f64 {
    u.x * v.y - u.y * v.x
}

/// A typed corner name, as text and trimmed (`String(slot).trim()`); absent is empty.
fn name_of(slot: Option<&CalValue>) -> String {
    match slot {
        None => String::new(),
        Some(CalValue::Str(s)) => js::trim(s).to_string(),
        Some(CalValue::Num(n)) => js::number_to_string(*n),
    }
}

#[derive(Debug, Clone, Default)]
pub struct TernaryAxes {
    pub calibration: Option<Calibration>,
    fit: Fit,
    range100: bool,
    names: [String; 3],
    metadata: AxesMetadata,
}

impl TernaryAxes {
    pub fn new() -> Self {
        Self::default()
    }

    /// Every call starts from nothing; the range and the typed names are kept as passed so a refused axes still
    /// saves what the user entered.
    pub fn calibrate(&mut self, calib: &Calibration, range100: bool) -> bool {
        self.calibration = Some(calib.clone());
        self.fit = Fit::default();
        self.range100 = range100;
        let corners = [calib.get_point(0), calib.get_point(1), calib.get_point(2)];
        self.names = [0, 1, 2].map(|i| name_of(corners[i].as_ref().and_then(|p| p.dz.as_ref())));
        let [Some(pa), Some(pb), Some(pc)] = corners else { return false };
        if calib.get_count() < 3 {
            return false;
        }

        let a = Corner { x: pa.px, y: pa.py };
        let ab = Corner { x: pb.px - a.x, y: pb.py - a.y };
        let ac = Corner { x: pc.px - a.x, y: pc.py - a.y };
        let det = cross(ab, ac);
        // Coincident or collinear corners enclose no triangle.
        if det == 0.0 || !det.is_finite() {
            return false;
        }
        self.fit = Fit { calibrated: true, a, ab, ac, det };
        true
    }

    pub fn is_range100(&self) -> bool {
        self.range100
    }

    /// The typed names, with A, B, C for corners left unnamed.
    pub fn get_corner_names(&self) -> Vec<String> {
        self.names
            .iter()
            .enumerate()
            .map(|(i, n)| if n.is_empty() { DEFAULT_NAMES[i].to_string() } else { n.clone() })
            .collect()
    }

    /// No inverse is offered for a ternary diagram; kept as a stub returning (0, 0).
    pub fn data_to_pixel(&self, _a: f64, _b: f64, _c: Option<f64>) -> (f64, f64) {
        (0.0, 0.0)
    }
}

impl PixelReadableAxes for TernaryAxes {
    fn pixel_to_data(&self, px: f64, py: f64) -> Vec<f64> {
        let Fit { a, ab, ac, det, calibrated } = self.fit;
        let ap = Corner { x: to_pixel(px) - a.x, y: to_pixel(py) - a.y };
        let b = cross(ap, ac) / det;
        let c = cross(ab, ap) / det;
        let scale = if calibrated && self.range100 { 100.0 } else { 1.0 };
        vec![(1.0 - b - c) * scale, b * scale, c * scale]
    }
}

impl DataMappableAxes for TernaryAxes {
    fn data_to_pixel(&self, x: f64, y: f64) -> (f64, f64) {
        TernaryAxes::data_to_pixel(self, x, y, None)
    }
}

impl Axes for TernaryAxes {
    fn calibration(&self) -> Option<&Calibration> {
        self.calibration.as_ref()
    }
    fn is_calibrated(&self) -> bool {
        self.fit.calibrated
    }
    fn get_metadata(&self) -> AxesMetadata {
        copy_metadata(Some(&self.metadata))
    }
    fn set_metadata(&mut self, obj: &AxesMetadata) {
        self.metadata = copy_metadata(Some(obj));
    }
    fn name(&self) -> &str {
        "Ternary"
    }
    fn num_calibration_points_required(&self) -> usize {
        3
    }
    fn get_dimensions(&self) -> usize {
        3
    }
    fn get_axes_labels(&self) -> Vec<String> {
        self.get_corner_names()
    }
}
