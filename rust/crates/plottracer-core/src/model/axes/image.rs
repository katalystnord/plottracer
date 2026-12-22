//! Rust port of `core/axes/image.ts`: the "no calibration" axes, where data coordinates are the pixel
//! coordinates. It is always calibrated and needs no reference points.

use super::axes_shared::copy_metadata;
use super::types::{Axes, AxesMetadata, PixelReadableAxes};
use crate::model::calibration::Calibration;
use crate::model::export_precision::DataMappableAxes;

#[derive(Debug, Clone, Default)]
pub struct ImageAxes {
    pub calibration: Option<Calibration>,
    metadata: AxesMetadata,
}

impl ImageAxes {
    pub fn new() -> Self {
        Self::default()
    }

    /// Nothing to compute; kept so generic code can call it on any axes.
    pub fn calibrate(&mut self) -> bool {
        true
    }

    pub fn data_to_pixel(&self, x: f64, y: f64) -> (f64, f64) {
        (x, y)
    }
}

impl PixelReadableAxes for ImageAxes {
    fn pixel_to_data(&self, px: f64, py: f64) -> Vec<f64> {
        vec![px, py]
    }
}

impl DataMappableAxes for ImageAxes {
    fn data_to_pixel(&self, x: f64, y: f64) -> (f64, f64) {
        ImageAxes::data_to_pixel(self, x, y)
    }
}

impl Axes for ImageAxes {
    fn calibration(&self) -> Option<&Calibration> {
        self.calibration.as_ref()
    }
    fn is_calibrated(&self) -> bool {
        true
    }
    fn get_metadata(&self) -> AxesMetadata {
        copy_metadata(Some(&self.metadata))
    }
    fn set_metadata(&mut self, obj: &AxesMetadata) {
        self.metadata = copy_metadata(Some(obj));
    }
    fn name(&self) -> &str {
        "Image"
    }
    fn num_calibration_points_required(&self) -> usize {
        0
    }
    fn get_dimensions(&self) -> usize {
        2
    }
    fn get_axes_labels(&self) -> Vec<String> {
        vec!["X".into(), "Y".into()]
    }
}
