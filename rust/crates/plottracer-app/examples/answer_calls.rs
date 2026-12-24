//! Answers what the benchmark harness asks of an engine, with the Rust one: see `rust/benchmark/engine-shim/calls.js`.
//!
//! `answer_calls calls.jsonl [--detector] > answers.jsonl`. With `--detector` the app's own chart-element detector
//! gives the bar reader its boxes, as it does in the app.

use plottracer_core::algorithms::blob_detect::BlobDetectOptions;
use plottracer_core::algorithms::category_extent::CategoryAxis;
use plottracer_core::algorithms::color_filter::{ColorFilterMode, FilterRegion};
use plottracer_core::algorithms::detected_bars::DetectedBarProposal;
use plottracer_engine::bar_detect_run::{run_bar_detect, BarDetectBaseline, BarDetectCategories};
use plottracer_engine::blob_detect_run::run_blob_detect;
use plottracer_engine::color_trace_run::{run_color_trace, DEFAULT_MAX_POINTS};
use plottracer_models::picture::Picture;
use plottracer_models::reader::{ModelDirs, Reader};
use plottracer_models::runtime::{Gpu, Stop};
use serde_json::{json, Value};
use std::io::Write;
use std::time::Duration;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let calls = std::fs::read_to_string(&args[0]).unwrap();
    let mut reader = args.iter().any(|a| a == "--detector").then(|| Reader::new(ModelDirs::find(), Gpu::new(None)));
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    let mut open = (String::new(), Vec::new(), 0usize, 0usize);
    let mut seen: Option<Vec<DetectedBarProposal>> = None;
    for line in calls.lines() {
        let call: Value = serde_json::from_str(line).unwrap();
        let file = call["file"].as_str().unwrap();
        if open.0 != file {
            let bytes = std::fs::read(file).unwrap();
            let size = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
            open = (file.to_string(), bytes[8..].to_vec(), size(0), size(4));
            seen = None;
        }
        let (rgba, w, h) = (&open.1, open.2, open.3);
        let num = |v: &Value| v.as_f64();
        let target: Vec<f64> = call["target"].as_array().unwrap().iter().filter_map(Value::as_f64).collect();
        let target: [f64; 3] = target.try_into().unwrap();
        let tolerance = num(&call["tolerance"]).unwrap();
        let r = &call["region"];
        let region = r.is_object().then(|| FilterRegion { x: num(&r["x"]).unwrap(), y: num(&r["y"]).unwrap(), width: num(&r["width"]).unwrap(), height: num(&r["height"]).unwrap() });
        let opts = BlobDetectOptions { track_membership: false, min_diameter: num(&call["opts"]["minDiameter"]), max_diameter: None };
        let mode = ColorFilterMode::Foreground;
        let point = |x: f64, y: f64| json!({ "x": x, "y": y });
        let answer = match call["what"].as_str().unwrap() {
            "trace" => run_color_trace(rgba, w, h, target, tolerance, mode, region.as_ref(), DEFAULT_MAX_POINTS).map(|r| json!({ "points": r.points.iter().map(|p| point(p.x, p.y)).collect::<Vec<_>>() })),
            "blobs" => run_blob_detect(rgba, w, h, target, tolerance, mode, region.as_ref(), opts).map(|r| json!({ "points": r.points.iter().map(|p| point(p.x, p.y)).collect::<Vec<_>>() })),
            _ => {
                if let (Some(reader), None) = (reader.as_mut(), &seen) {
                    let found = reader.detect_bars(&Picture::new(rgba, w, h).unwrap(), &Stop::after(Duration::from_secs(60))).unwrap();
                    seen = Some(found.iter().map(|b| DetectedBarProposal { x0: b.r#box.x0, y0: b.r#box.y0, x1: b.r#box.x1, y1: b.r#box.y1, score: b.score }).collect());
                }
                let c = &call["categories"];
                let categories = c.is_object().then(|| BarDetectCategories {
                    dividers: c["dividers"].as_array().unwrap().iter().filter_map(Value::as_f64).collect(),
                    category_axis: if c["categoryAxis"] == "y" { CategoryAxis::Y } else { CategoryAxis::X },
                    expected: None,
                });
                let b = &call["baseline"];
                let baseline = b.is_object().then(|| BarDetectBaseline { at_pixel: num(&b["atPixel"]).unwrap(), tolerance_px: num(&b["tolerancePx"]).unwrap() });
                run_bar_detect(rgba, w, h, target, tolerance, mode, region.as_ref(), opts, categories.as_ref(), baseline, None, seen.as_deref().unwrap_or(&[])).map(|r| {
                    json!({
                        "boxes": r.boxes.iter().map(|b| json!({ "start": point(b.start.x, b.start.y), "end": point(b.end.x, b.end.y) })).collect::<Vec<_>>(),
                        "joinedAcrossBaseline": r.joined_across_baseline,
                        "swatchSuspects": r.swatch_suspects,
                    })
                })
            }
        };
        let answer = answer.unwrap_or_else(|e| json!({ "error": e }));
        writeln!(out, "{}", json!({ "what": call["what"], "target": call["target"], "answer": answer })).unwrap();
    }
}
