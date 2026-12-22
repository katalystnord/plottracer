//! Rust port of `engine/spiderTraceRun.ts`: the spider color-trace policy on top of `algorithms::spider_trace`.
//! The calibrated rays do the reducing: one reading per axis, read where the series crosses that axis, the only
//! place a radar chart states a number.
//!
//! Assist, never sweep: one READING per spoke, each carrying why it is or is not offered, and nothing recorded
//! here. Where the evidence is ambiguous the reading is None and the runs ride along, so the user is shown what
//! was found.

use plottracer_core::algorithms::color_filter::{color_filter, ColorFilterMode, FilterRegion, Rgb};
use plottracer_core::algorithms::find_lines::geom::js;
use plottracer_core::algorithms::spider_trace::{trace_spider_along_spokes, SpiderTraceOptions, SpokeRay, SpokeReason, SpokeRun};
use plottracer_core::model::axes::spider::SpiderAxes;
use plottracer_core::model::axes::types::Axes;

#[derive(Clone, Debug, PartialEq)]
pub struct SpiderReading {
    /// Spoke index: the slot, the table row, this reading belongs to.
    pub index: usize,
    /// The axis's name, for the message; empty when the figure's was illegible.
    pub name: String,
    /// Image pixel to record, or None where nothing is offered.
    pub point: Option<(f64, f64)>,
    /// The value that pixel reads on this axis's scale, for the report only (the record derives it from the
    /// stored pixel, as every other capture does).
    pub value: Option<f64>,
    /// None when one unambiguous crossing was found.
    pub reason: Option<SpokeReason>,
    /// Every stretch of the color along the ray, so an ambiguous refusal can show its evidence.
    pub runs: Vec<SpokeRun>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SpiderTraceRunSuccess {
    pub readings: Vec<SpiderReading>,
    /// Matched-pixel count, for the over-broad warning the curve trace gives too.
    pub matched: usize,
}

const MIN_MATCHED_PIXELS: usize = 3;

pub const NOT_CALIBRATED: &str = "Calibrate the axes first - a trace along the rays needs them.";
pub const NO_MATCH: &str = "No pixels matched that colour. Repick the series colour, or raise the tolerance.";

/// The bounding box of the calibrated spider as a filter region: the center plus every spoke's known point,
/// grown by the overshoot the tracer looks through. Radar charts put axis labels outside that box in the grid's
/// ink, so a first pass stays inside the web. None when there are no calibrated axes (the ordinary state until
/// the walk is finished) or the box is empty. The TypeScript default overshoot is 0.15.
pub fn spider_box_region(axes: Option<&SpiderAxes>, overshoot: f64) -> Option<FilterRegion> {
    let axes = axes.filter(|a| a.is_calibrated())?;
    let origin = axes.get_origin();
    let mut xs = vec![origin.0];
    let mut ys = vec![origin.1];
    for spoke in axes.get_spokes() {
        let reach = spoke.length_px * (1.0 + overshoot);
        xs.push(origin.0 + reach * spoke.ux);
        ys.push(origin.1 + reach * spoke.uy);
    }
    let x = js::min_of(xs.iter().copied());
    let y = js::min_of(ys.iter().copied());
    let width = js::max_of(xs.iter().copied()) - x;
    let height = js::max_of(ys.iter().copied()) - y;
    if width > 0.0 && height > 0.0 { Some(FilterRegion { x, y, width, height }) } else { None }
}

/// Walk every calibrated ray through the color mask and report what crosses it. Refuses with a message when the
/// axes are not calibrated, or when almost nothing matched (the rule `run_color_trace` follows).
pub fn run_spider_trace(
    data: &[u8],
    width: usize,
    height: usize,
    axes: Option<&SpiderAxes>,
    target: Rgb,
    tolerance: f64,
    mode: ColorFilterMode,
    region: Option<&FilterRegion>,
    options: &SpiderTraceOptions,
) -> Result<SpiderTraceRunSuccess, String> {
    let Some(axes) = axes.filter(|a| a.is_calibrated()) else {
        return Err(NOT_CALIBRATED.to_string());
    };
    let f = color_filter(data, width, height, target, tolerance, mode, region);
    if f.count < MIN_MATCHED_PIXELS {
        return Err(NO_MATCH.to_string());
    }
    let origin = axes.get_origin();
    let spokes = axes.get_spokes();
    let rays: Vec<SpokeRay> = spokes.iter().map(|s| SpokeRay { ux: s.ux, uy: s.uy, length_px: s.length_px }).collect();
    let candidates = trace_spider_along_spokes(&f.mask, width, height, origin, &rays, options);
    let readings = candidates
        .into_iter()
        .map(|c| {
            let spoke = &spokes[c.index];
            let point = c.at_px.map(|t| (origin.0 + t * spoke.ux, origin.1 + t * spoke.uy));
            // Read back through the same projection the capture path uses, so the number reported can never
            // drift from the number recorded.
            let value = point.map(|(x, y)| axes.project_on_spoke(c.index, x, y).expect("a traced spoke exists").value);
            SpiderReading { index: c.index, name: axes.get_spoke_label(c.index), point, value, reason: c.reason, runs: c.runs }
        })
        .collect();
    Ok(SpiderTraceRunSuccess { readings, matched: f.count })
}
