mod common;
use common::*;
use plottracer_core::model::date_conversion::{Clock, Utc};
use plottracer_core::model::display_precision::make_display_rounder;
use plottracer_core::model::export_precision::DataMappableAxes;
use plottracer_core::model::plot_data_axes::axes_from_entry;
use serde_json::{json, Value};

#[test]
fn matches_the_typescript() {
    replay("display_precision", 1e-9, |c| {
        if c.fn_name != "rounder" {
            return None;
        }
        let clock = Clock::new(num(&c.input["now"]), &Utc);
        let axes = if c.input["entry"].is_null() { None } else { Some(axes_from_entry(&c.input["entry"], &clock).unwrap().unwrap().axes) };
        let rounder = make_display_rounder(axes.as_ref().map(|a| a as &dyn DataMappableAxes));
        let (px, py, scalar) = (num(&c.input["px"]), num(&c.input["py"]), num(&c.input["scalar"]));
        let coords: Vec<f64> = c.input["coords"].as_array().unwrap().iter().map(num).collect();
        let all = |f: &dyn Fn(usize) -> f64| Value::Array((0..coords.len()).map(|d| enc(f(d))).collect());
        Some(json!({
            "atPixel": all(&|d| rounder.at_pixel(px, py, &coords, d)),
            "scalarAtPixel": all(&|d| rounder.scalar_at_pixel(scalar, px, py, d)),
            "atData": all(&|d| rounder.at_data(&coords, d)),
            "scalarAtData": all(&|d| rounder.scalar_at_data(scalar, &coords, d)),
        }))
    });
}
