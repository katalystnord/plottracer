//! Rust port of `engine/canvasView.ts`: the canvas view transform (fit, cursor-centered zoom, pan,
//! screen/image conversion, click-versus-drag), framework-free.

use plottracer_core::algorithms::find_lines::geom::js;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewState {
    pub scale: f64,
    pub offset_x: f64,
    pub offset_y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewLimits {
    pub min_scale: f64,
    pub max_scale: f64,
}

pub const DEFAULT_VIEW_LIMITS: ViewLimits = ViewLimits { min_scale: 0.05, max_scale: 20.0 };
pub const CLICK_DRAG_THRESHOLD_PX: f64 = 4.0;

/// Scale an image to fit inside a container, centered, without upscaling past 1:1.
pub fn fit_to_container(image_width: f64, image_height: f64, container_width: f64, container_height: f64) -> ViewState {
    let scale = js::min(js::min(container_width / image_width, container_height / image_height), 1.0);
    ViewState {
        scale,
        offset_x: (container_width - image_width * scale) / 2.0,
        offset_y: (container_height - image_height * scale) / 2.0,
    }
}

/// Scale the view by a factor, keeping the point under (center_x, center_y) fixed: what wheel zoom, the menu's
/// Zoom In/Out and Actual Size all need.
pub fn zoom_by_factor(view: ViewState, center_x: f64, center_y: f64, factor: f64, limits: ViewLimits) -> ViewState {
    let new_scale = js::min(limits.max_scale, js::max(limits.min_scale, view.scale * factor));
    let image_x = (center_x - view.offset_x) / view.scale;
    let image_y = (center_y - view.offset_y) / view.scale;
    ViewState { scale: new_scale, offset_x: center_x - image_x * new_scale, offset_y: center_y - image_y * new_scale }
}

/// A zoom scale as a 0..100 slider position on a LOGARITHMIC axis: the range spans about 400x, and on a log axis
/// the midpoint of the default limits is exactly 100%.
pub fn scale_to_slider(scale: f64, limits: ViewLimits) -> f64 {
    let clamped = js::min(limits.max_scale, js::max(limits.min_scale, scale));
    let t = js::ln(clamped / limits.min_scale) / js::ln(limits.max_scale / limits.min_scale);
    t * 100.0
}

/// The inverse of [`scale_to_slider`].
pub fn slider_to_scale(slider_value: f64, limits: ViewLimits) -> f64 {
    let t = js::min(100.0, js::max(0.0, slider_value)) / 100.0;
    limits.min_scale * js::pow(limits.max_scale / limits.min_scale, t)
}

/// Zoom by a wheel delta, keeping the point under (screen_x, screen_y) fixed.
pub fn zoom_at(view: ViewState, screen_x: f64, screen_y: f64, wheel_delta_y: f64, limits: ViewLimits) -> ViewState {
    zoom_by_factor(view, screen_x, screen_y, js::exp(-wheel_delta_y * 0.001), limits)
}

/// Pan by a screen-space delta.
pub fn pan_by(view: ViewState, dx: f64, dy: f64) -> ViewState {
    ViewState { scale: view.scale, offset_x: view.offset_x + dx, offset_y: view.offset_y + dy }
}

pub fn screen_to_image(view: ViewState, screen_x: f64, screen_y: f64) -> (f64, f64) {
    ((screen_x - view.offset_x) / view.scale, (screen_y - view.offset_y) / view.scale)
}

pub fn image_to_screen(view: ViewState, image_x: f64, image_y: f64) -> (f64, f64) {
    (image_x * view.scale + view.offset_x, image_y * view.scale + view.offset_y)
}

/// A press-and-release counts as a click rather than a drag-pan when it moved at most `threshold` px.
pub fn is_click(start_x: f64, start_y: f64, end_x: f64, end_y: f64, threshold: f64) -> bool {
    js::hypot2(end_x - start_x, end_y - start_y) <= threshold
}
