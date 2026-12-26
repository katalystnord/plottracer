//! Bindings for running `plottracer-core` inside today's app, one TypeScript module at a time.
//!
//! Each bound module has a bridge file in `rust/wasm/bridge/` with the TypeScript module's exact API; the
//! `rustSwap` Vite plugin (`rust/wasm/rustSwap.ts`) redirects the module to its bridge when `PLOTTRACER_RUST=1`,
//! and the module's own TypeScript unit tests then run against the Rust (`rust/wasm/vitest.rust.config.ts`).
//! The functions here only translate arguments; behavior lives in `plottracer-core`.

use plottracer_core::algorithms::color_filter as cf;
use wasm_bindgen::prelude::*;

/// `colorFilter`'s result: the 0/1 mask and its count.
#[wasm_bindgen]
pub struct ColorFilterResult {
    mask: Vec<u8>,
    count: usize,
}

#[wasm_bindgen]
impl ColorFilterResult {
    #[wasm_bindgen(getter)]
    pub fn mask(&self) -> Vec<u8> {
        self.mask.clone()
    }
    #[wasm_bindgen(getter)]
    pub fn count(&self) -> usize {
        self.count
    }
}

/// `colorFilter(src, width, height, target, tolerance, mode, region)`. `region` is `[x, y, width, height]` or
/// empty for the whole image.
#[wasm_bindgen(js_name = colorFilter)]
#[allow(clippy::too_many_arguments)]
pub fn color_filter(
    src: &[u8],
    width: usize,
    height: usize,
    tr: f64,
    tg: f64,
    tb: f64,
    tolerance: f64,
    background: bool,
    region: &[f64],
) -> Result<ColorFilterResult, JsError> {
    check::image(src, width, height)?;
    let region = (region.len() == 4).then(|| cf::FilterRegion { x: region[0], y: region[1], width: region[2], height: region[3] });
    let mode = if background { cf::ColorFilterMode::Background } else { cf::ColorFilterMode::Foreground };
    let r = cf::color_filter(src, width, height, [tr, tg, tb], tolerance, mode, region.as_ref());
    Ok(ColorFilterResult { mask: r.mask, count: r.count })
}

/// `maskToRGBA(mask, width, height, rgba)`.
#[wasm_bindgen(js_name = maskToRGBA)]
pub fn mask_to_rgba(mask: &[u8], width: usize, height: usize, r: f64, g: f64, b: f64, a: f64) -> Result<Vec<u8>, JsError> {
    check::mask(mask, width, height)?;
    Ok(cf::mask_to_rgba(mask, width, height, [r, g, b, a]))
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = console, js_name = error)]
    fn console_error(message: &str);
}

/// A panic in wasm traps, and all JavaScript sees is "unreachable": this puts the panic's own message and place
/// (`panicked at crates/...rs:LINE`) on the console first, so a failure in the app can be traced to its line.
#[wasm_bindgen(start)]
pub fn start() {
    std::panic::set_hook(Box::new(|info| console_error(&format!("plottracer-wasm {info}"))));
}

mod check;
mod simple;
mod marshal;
mod pixels;
mod fit;
mod errors;
mod ticks;
mod color;
mod grid;
mod nonlinear;
mod markers;
mod bars;
mod model;
mod model2;
mod heatmap_grid;
mod banded;
