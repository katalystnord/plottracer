//! Rust port of `core/axes/map.ts`: a uniform scale for maps and micrographs. The two ends of a scale bar are
//! clicked and its real length typed. Pixels then convert to real-world coordinates (origin top-left or
//! bottom-left), distances and areas.

use super::axes_shared::{copy_metadata, parse_plain_number, to_pixel};
use super::types::{Axes, AxesMetadata, PixelReadableAxes};
use crate::model::calibration::{CalValue, Calibration};
use crate::model::export_precision::DataMappableAxes;
use crate::model::math_functions::js;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OriginLocation {
    #[default]
    TopLeft,
    BottomLeft,
}

impl OriginLocation {
    /// `'top-left'` or `'bottom-left'`; anything else is not an origin.
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "top-left" => Some(OriginLocation::TopLeft),
            "bottom-left" => Some(OriginLocation::BottomLeft),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            OriginLocation::TopLeft => "top-left",
            OriginLocation::BottomLeft => "bottom-left",
        }
    }
}

#[derive(Debug, Clone)]
pub struct MapAxes {
    pub calibration: Option<Calibration>,
    calibrated: bool,
    units_per_pixel: f64,
    scale_length: f64,
    units: Option<String>,
    origin: OriginLocation,
    image_height: f64,
    metadata: AxesMetadata,
}

impl Default for MapAxes {
    fn default() -> Self {
        MapAxes {
            calibration: None,
            calibrated: false,
            units_per_pixel: f64::NAN,
            scale_length: 0.0,
            units: None,
            origin: OriginLocation::TopLeft,
            image_height: 0.0,
            metadata: AxesMetadata::new(),
        }
    }
}

impl MapAxes {
    pub fn new() -> Self {
        Self::default()
    }

    /// Every call starts from nothing. What the user typed is kept wherever it is usable, so a refused axes still
    /// saves those entries. `origin_location` is the text as stored (None means top-left); an unknown origin is
    /// stored as top-left and refused, because an unknown origin has no Y reading. `scale_length` and
    /// `image_height` may be numbers or text, as in a project file.
    pub fn calibrate(
        &mut self,
        calib: &Calibration,
        scale_length: &CalValue,
        scale_units: Option<&str>,
        origin_location: Option<&str>,
        image_height: &CalValue,
    ) -> bool {
        self.calibration = Some(calib.clone());
        self.calibrated = false;
        self.units_per_pixel = f64::NAN;
        self.units = scale_units.map(str::to_string);
        let origin = OriginLocation::parse(origin_location.unwrap_or("top-left"));
        self.origin = origin.unwrap_or(OriginLocation::TopLeft);
        // `parsePlainNumber(String(scale_length))`: a number's text reads back as the number.
        let length = match scale_length {
            CalValue::Num(n) => {
                if n.is_finite() {
                    Some(*n + 0.0)
                } else {
                    None
                }
            }
            s => parse_plain_number(Some(s)),
        };
        self.scale_length = match length {
            Some(l) if l > 0.0 => l,
            _ => 0.0,
        };
        // `parseFloat(String(image_height))`.
        let height = match image_height {
            CalValue::Num(n) => *n + 0.0,
            CalValue::Str(s) => js::parse_float(s),
        };
        self.image_height = if height.is_finite() { height } else { 0.0 };

        let (Some(a), Some(b)) = (calib.get_point(0), calib.get_point(1)) else { return false };
        if calib.get_count() < 2 {
            return false;
        }
        let bar_px = js::hypot(b.px - a.px, b.py - a.py);
        if !(bar_px > 0.0) {
            return false;
        }
        let Some(length) = length else { return false };
        if !(length > 0.0) || !length.is_finite() {
            return false;
        }
        if !height.is_finite() {
            return false;
        }
        if origin.is_none() {
            return false;
        }

        self.units_per_pixel = length / bar_px;
        self.calibrated = true;
        true
    }

    pub fn pixel_to_data_distance(&self, distance_px: f64) -> f64 {
        distance_px * self.units_per_pixel
    }

    pub fn pixel_to_data_area(&self, area_px: f64) -> f64 {
        area_px * self.units_per_pixel * self.units_per_pixel
    }

    /// No inverse is offered for a scale bar; kept as a stub returning (0, 0).
    pub fn data_to_pixel(&self, _a: f64, _b: f64, _c: Option<f64>) -> (f64, f64) {
        (0.0, 0.0)
    }

    pub fn get_scale_length(&self) -> f64 {
        self.scale_length
    }

    pub fn get_units(&self) -> Option<&str> {
        self.units.as_deref()
    }

    pub fn get_origin_location(&self) -> OriginLocation {
        self.origin
    }

    pub fn get_image_height(&self) -> f64 {
        self.image_height
    }
}

impl PixelReadableAxes for MapAxes {
    fn pixel_to_data(&self, px: f64, py: f64) -> Vec<f64> {
        let k = self.units_per_pixel;
        let px = to_pixel(px);
        let py = to_pixel(py);
        // The bottom pixel row is Y = 0 when the origin is at the bottom.
        let y = if self.origin == OriginLocation::BottomLeft { self.image_height - py - 1.0 } else { py };
        vec![px * k, y * k]
    }
}

impl DataMappableAxes for MapAxes {
    fn data_to_pixel(&self, x: f64, y: f64) -> (f64, f64) {
        MapAxes::data_to_pixel(self, x, y, None)
    }
}

impl Axes for MapAxes {
    fn calibration(&self) -> Option<&Calibration> {
        self.calibration.as_ref()
    }
    fn is_calibrated(&self) -> bool {
        self.calibrated
    }
    fn get_metadata(&self) -> AxesMetadata {
        copy_metadata(Some(&self.metadata))
    }
    fn set_metadata(&mut self, obj: &AxesMetadata) {
        self.metadata = copy_metadata(Some(obj));
    }
    fn name(&self) -> &str {
        "Map"
    }
    fn num_calibration_points_required(&self) -> usize {
        2
    }
    fn get_dimensions(&self) -> usize {
        2
    }
    fn get_axes_labels(&self) -> Vec<String> {
        vec!["X".into(), "Y".into()]
    }
}
