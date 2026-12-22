//! Rust port of `core/axes/types.ts`: the minimum shape shared by every axes class, so generic code (the data
//! model, the calibration session, the importers) can hold any of them.
//!
//! `calibrate` and `data_to_pixel` are left out on purpose: their parameters differ from one axes type to the
//! next. Reading a pixel comes from [`PixelReadableAxes`], which export precision needs on its own.

use crate::model::calibration::Calibration;
pub use crate::model::export_precision::PixelReadableAxes;

/// Free-form per-axes metadata; it never affects a reading.
pub type AxesMetadata = serde_json::Map<String, serde_json::Value>;

/// What every axes instance offers, including the descriptive methods the TypeScript calls `AxesStatic`.
pub trait Axes: PixelReadableAxes {
    /// The calibration last passed to `calibrate`, kept even when it was refused.
    fn calibration(&self) -> Option<&Calibration>;
    fn is_calibrated(&self) -> bool;
    /// A copy: a caller can never reach into the stored metadata.
    fn get_metadata(&self) -> AxesMetadata;
    fn set_metadata(&mut self, obj: &AxesMetadata);
    fn name(&self) -> &str;
    fn num_calibration_points_required(&self) -> usize;
    fn get_dimensions(&self) -> usize;
    fn get_axes_labels(&self) -> Vec<String>;
}
