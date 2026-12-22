//! Replays rust/golden/data/engine_color_trace_report.json: every sentence a color trace says, exact.

mod common;

use common::{enc, num, replay, Case};
use plottracer_engine::axes_type_configs::AutoExtractKind;
use plottracer_engine::color_trace_report::*;
use serde_json::{json, Value};

fn run(c: &Case) -> Option<Value> {
    let i = &c.input;
    let (m, w, h) = (|| num(&i["m"]), || num(&i["w"]), || num(&i["h"]));
    let n = || i["n"].as_u64().unwrap() as usize;
    Some(match c.fn_name.as_str() {
        "colorTraceRefusal" => {
            let kind = i["kind"].as_str().map(|k| match k {
                "curve" => AutoExtractKind::Curve,
                "along-axes" => AutoExtractKind::AlongAxes,
                "bounding-box" => AutoExtractKind::BoundingBox,
                _ => AutoExtractKind::None,
            });
            json!(color_trace_refusal(i["isCalibrated"].as_bool().unwrap(), kind, i["hasSlots"].as_bool().unwrap(), i["hasImage"].as_bool().unwrap()))
        }
        "formatCount" => json!(format_count(num(&i["n"]))),
        "overBroadNote" => {
            let (pct, warn) = over_broad_note(m(), w(), h());
            json!({"pct": enc(pct), "warn": warn})
        }
        "barTraceReport" => json!(bar_trace_report(n(), i["noun"].as_str().unwrap(), m(), w(), h())),
        "blobTraceReport" => json!(blob_trace_report(n(), m(), w(), h())),
        "curveTraceReport" => json!(curve_trace_report(n(), m(), w(), h())),
        "spiderTraceReport" => {
            let readings: Vec<ReportedReading> = i["readings"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| ReportedReading {
                    index: r["index"].as_u64().unwrap() as usize,
                    name: r["name"].as_str().unwrap().into(),
                    has_point: r["point"].as_bool().unwrap(),
                    reason: r["reason"].as_str().map(|s| match s {
                        "none-found" => ReadingReason::NoneFound,
                        "ambiguous" => ReadingReason::Ambiguous,
                        _ => ReadingReason::Clipped,
                    }),
                })
                .collect();
            json!(spider_trace_report(&readings, i["placed"].as_u64().unwrap() as usize, m(), w(), h()))
        }
        "categoryMissReport" => {
            let names: Vec<String> = i["names"].as_array().unwrap().iter().map(|s| s.as_str().unwrap().into()).collect();
            json!(category_miss_report(&names))
        }
        "swatchHoldBackOffer" => swatch_hold_back_offer(i["held"].as_i64().unwrap()).map_or(Value::Null, |(s, a)| json!({"sentence": s, "action": a})),
        "emptyCategoryNames" => {
            let bands: Vec<f64> = i["bands"].as_array().unwrap().iter().map(num).collect();
            let shift = i["shift"].as_i64().unwrap();
            let cats: Vec<String> = i["categories"].as_array().unwrap().iter().map(|s| s.as_str().unwrap().into()).collect();
            json!(empty_category_names(&bands, &|b| b as i64 + shift, &cats))
        }
        _ => return None,
    })
}

#[test]
fn color_trace_report_matches_the_typescript() {
    replay("engine_color_trace_report", 0.0, run);
}
