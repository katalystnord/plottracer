mod common;
use common::*;
use plottracer_core::algorithms::blob_detect::BlobDetectOptions;
use plottracer_core::algorithms::category_extent::CategoryAxis;
use plottracer_core::algorithms::color_filter::{ColorFilterMode, FilterRegion};
use plottracer_core::algorithms::detected_bars::{BarBox, DetectedBarProposal};
use plottracer_core::algorithms::rule_join::SeveringRule;
use plottracer_core::algorithms::segment_fill::Point2D;
use plottracer_engine::bar_detect_run::*;
use plottracer_engine::image_edit::{apply_image_edit_op, ImageEditOp};
use serde_json::{json, Map, Value};

fn hex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
}
/// An image argument: `{w, h, hex}`, `{w, h, pal, idx}` (a palette and one base-36 index per pixel) or `{file}`.
fn image(v: &Value) -> (Vec<u8>, usize, usize) {
    if let Some(f) = v["file"].as_str() {
        let im = read_png(f);
        return (im.data, im.width, im.height);
    }
    let (w, h) = (v["w"].as_u64().unwrap() as usize, v["h"].as_u64().unwrap() as usize);
    if let Some(idx) = v["idx"].as_str() {
        let pal: Vec<Vec<u8>> = v["pal"].as_array().unwrap().iter().map(|c| c.as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u8).collect()).collect();
        return (idx.chars().flat_map(|ch| pal[ch.to_digit(36).unwrap() as usize].clone()).collect(), w, h);
    }
    (hex(v["hex"].as_str().unwrap()), w, h)
}
fn absent(v: &Value) -> bool {
    v.is_null() || v.as_str() == Some("__undefined__")
}
fn opt(v: &Value) -> Option<f64> {
    if absent(v) { None } else { Some(num(v)) }
}
fn rgb(v: &Value) -> [f64; 3] {
    [num(&v[0]), num(&v[1]), num(&v[2])]
}
fn region(v: &Value) -> Option<FilterRegion> {
    if absent(v) { None } else { Some(FilterRegion { x: num(&v["x"]), y: num(&v["y"]), width: num(&v["width"]), height: num(&v["height"]) }) }
}
fn axis(v: &Value) -> CategoryAxis {
    if v.as_str() == Some("y") { CategoryAxis::Y } else { CategoryAxis::X }
}
fn at_tol(v: &Value) -> Option<(f64, f64)> {
    if absent(v) { None } else { Some((num(&v["atPixel"]), num(&v["tolerancePx"]))) }
}
fn pt(p: &Point2D) -> Value {
    json!({ "x": enc(p.x), "y": enc(p.y) })
}
fn bx(b: &BarBox) -> Value {
    json!({ "start": pt(&b.start), "end": pt(&b.end) })
}
fn boxes(v: &[BarBox]) -> Value {
    Value::Array(v.iter().map(bx).collect())
}
fn to_box(v: &Value) -> BarBox {
    BarBox { start: Point2D { x: num(&v["start"]["x"]), y: num(&v["start"]["y"]) }, end: Point2D { x: num(&v["end"]["x"]), y: num(&v["end"]["y"]) } }
}

#[test]
fn matches_the_typescript() {
    replay("engine_bar_detect_run", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "runBarDetect" => {
                let (mut d, mut w, mut h) = image(&i[0]);
                if let Some(op) = i[0]["turned"].as_str() {
                    let t = apply_image_edit_op(ImageEditOp::parse(op).unwrap(), &d, w, h);
                    (d, w, h) = (t.data, t.width, t.height);
                }
                let mode = if i[3].as_str() == Some("background") { ColorFilterMode::Background } else { ColorFilterMode::Foreground };
                let o = &i[5];
                let opts = if absent(o) {
                    BlobDetectOptions::default()
                } else {
                    BlobDetectOptions { track_membership: false, min_diameter: opt(&o["minDiameter"]), max_diameter: opt(&o["maxDiameter"]) }
                };
                let cats = if absent(&i[6]) {
                    None
                } else {
                    Some(BarDetectCategories {
                        dividers: i[6]["dividers"].as_array().unwrap().iter().map(num).collect(),
                        category_axis: axis(&i[6]["categoryAxis"]),
                        expected: if i[6].get("expected").is_some_and(|e| !absent(e)) { Some(i[6]["expected"].as_u64().unwrap() as usize) } else { None },
                    })
                };
                let baseline = at_tol(&i[7]).map(|(a, t)| BarDetectBaseline { at_pixel: a, tolerance_px: t });
                let severed = at_tol(&i[8]).map(|(a, t)| SeveringRule { at_pixel: a, tolerance_px: t });
                let detected: Vec<DetectedBarProposal> = if i.as_array().unwrap().len() > 9 && !absent(&i[9]) {
                    i[9].as_array()
                        .unwrap()
                        .iter()
                        .map(|p| DetectedBarProposal { x0: num(&p["x0"]), y0: num(&p["y0"]), x1: num(&p["x1"]), y1: num(&p["y1"]), score: num(&p["score"]) })
                        .collect()
                } else {
                    Vec::new()
                };
                match run_bar_detect(&d, w, h, rgb(&i[1]), num(&i[2]), mode, region(&i[4]).as_ref(), opts, cats.as_ref(), baseline, severed, &detected) {
                    Err(e) => json!({ "error": e }),
                    Ok(s) => {
                        let mut m = Map::new();
                        m.insert("boxes".into(), boxes(&s.boxes));
                        m.insert("matched".into(), json!(s.matched));
                        m.insert("blobs".into(), json!(s.blobs));
                        if let Some(e) = &s.expectation {
                            m.insert("expectation".into(), json!({ "expected": e.expected, "found": e.found, "complete": e.complete, "emptyBands": e.empty_bands }));
                        }
                        if let Some(sw) = &s.swatch_suspects {
                            m.insert("swatchSuspects".into(), json!(sw));
                        }
                        if let Some(n) = s.joined_across_baseline {
                            m.insert("joinedAcrossBaseline".into(), json!(n));
                        }
                        if let Some(n) = s.joined_across_hatch {
                            m.insert("joinedAcrossHatch".into(), json!(n));
                        }
                        let (file, hold) = partition_swatch_suspects(&s);
                        m.insert("partition".into(), json!({ "file": boxes(&file), "holdBack": boxes(&hold) }));
                        Value::Object(m)
                    }
                }
            }
            "swatchSuspectsIn" => {
                let bs: Vec<BarBox> = i[0].as_array().unwrap().iter().map(to_box).collect();
                let (a, t) = at_tol(&i[2]).unwrap();
                json!(swatch_suspects_in(&bs, axis(&i[1]), BarDetectBaseline { at_pixel: a, tolerance_px: t }))
            }
            "cutEdgeLines" => {
                let (w, h) = (i[0]["w"].as_u64().unwrap() as usize, i[0]["h"].as_u64().unwrap() as usize);
                let mut mask: Vec<u8> = i[0]["mask"].as_str().unwrap().bytes().map(|b| b - b'0').collect();
                cut_edge_lines(&mut mask, w, h, &region(&i[1]).unwrap());
                json!(mask.iter().map(|b| (b + b'0') as char).collect::<String>())
            }
            _ => return None,
        })
    });
}
