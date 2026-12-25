//! The models' answers against today's app's own (`rust/golden/gen/models.gen.ts`), on the same figures.
//!
//! Text, classes and graph types must be the same; numbers within the tolerances below. Reads with the same model files
//! as today's app, the ones in ui/ of plottracer-ts (its `npm run models`), beside this repository or at PLOTTRACER_TS, not the packed ones; a missing one fails, it is never skipped. `cargo test -- --nocapture` prints the figures.

use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_engine::image_edit::CropRect;
use plottracer_engine::label_calibration::{AxesFromLabels, AxisFromLabels};
use plottracer_engine::ocr_words_to_ticks::Along;
use plottracer_models::reader::{About, Band, ModelDirs};
use plottracer_models::{Models, Picture};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;

/// Pixels, for a box; the score and the confidence as shares of one.
const BOX_PX: f64 = 0.05;
const SHARE: f64 = 0.001;

fn boxed(b: &IBox) -> Value {
    json!({ "x0": b.x0, "y0": b.y0, "x1": b.x1, "y1": b.y1 })
}

fn axis(a: &AxisFromLabels) -> Value {
    let pairs: Vec<Value> = a.pairs.iter().map(|p| json!({ "value": p.value, "label": p.label, "tick": p.tick })).collect();
    match &a.outcome {
        Ok(r) => json!({ "ok": true, "log": r.log, "side": r.side.as_str(), "pairs": pairs }),
        Err(e) => json!({ "ok": false, "reason": e, "pairs": pairs }),
    }
}

fn axes(a: &AxesFromLabels) -> Value {
    json!({ "x": axis(&a.x), "y": axis(&a.y) })
}

/// The largest difference between two numbers in the same place, by key; None when anything but a number differs.
fn worst(want: &Value, got: &Value, key: &str, at: &str, by: &mut BTreeMap<String, f64>) -> Result<(), String> {
    match (want, got) {
        (Value::Number(a), Value::Number(b)) => {
            let d = (a.as_f64().unwrap() - b.as_f64().unwrap()).abs();
            let e = by.entry(key.to_string()).or_default();
            *e = e.max(d);
            Ok(())
        }
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                return Err(format!("{at}: {} wanted, {} given", a.len(), b.len()));
            }
            a.iter().zip(b).enumerate().try_for_each(|(i, (x, y))| worst(x, y, key, &format!("{at}[{i}]"), by))
        }
        // what the app keeps beyond this is checked by the engine's own replays
        (Value::Object(a), Value::Object(b)) => b.iter().try_for_each(|(k, y)| worst(a.get(k).unwrap_or(&Value::Null), y, k, &format!("{at}.{k}"), by)),
        _ if want == got => Ok(()),
        _ => Err(format!("{at}: {want} wanted, {got} given")),
    }
}

fn rect(v: &Value) -> CropRect {
    let n = |k: &str| v[k].as_f64().unwrap();
    CropRect { x: n("x"), y: n("y"), width: n("width"), height: n("height") }
}

fn refused(r: Result<Value, String>) -> Value {
    r.unwrap_or_else(|e| json!({ "error": e }))
}

#[test]
#[ignore = "needs the original models of plottracer-ts, 110 MB that are not in git"]
fn the_models_answer_as_in_todays_app() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let cases: Value = serde_json::from_slice(&std::fs::read(root.join("rust/golden/data/models.json")).unwrap()).unwrap();
    let models = Models::new(ModelDirs::under(&std::env::var_os("PLOTTRACER_TS").map_or_else(|| root.join("../plottracer-ts"), Into::into).join("ui")), None);
    let mut images: BTreeMap<String, Arc<image::RgbaImage>> = BTreeMap::new();
    let mut failures = Vec::new();
    let mut by: BTreeMap<String, BTreeMap<String, f64>> = BTreeMap::new();
    let mut times: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    let cases = cases["cases"].as_array().unwrap();
    assert!(!cases.is_empty());
    // every 8th by default; PLOTTRACER_GOLDEN=all runs the 367, some five minutes
    let step = if std::env::var("PLOTTRACER_GOLDEN").is_ok_and(|v| v == "all") { 1 } else { 8 };
    let mut borderline = 0;
    for (i, c) in cases.iter().enumerate().step_by(step) {
        let (name, input) = (c["fn"].as_str().unwrap().to_string(), c["input"].clone());
        let file = input[0].as_str().unwrap().to_string();
        let img = images.entry(file.clone()).or_insert_with(|| Arc::new(image::open(root.join(&file)).unwrap().to_rgba8())).clone();
        let what = name.clone();
        let t = Instant::now();
        let got = models
            .ask(
                About::Text,
                move |r, stop| {
                    let p = Picture::new(img.as_raw(), img.width() as usize, img.height() as usize).unwrap();
                    Ok(match what.as_str() {
                        "suggest" => {
                            let (own, docling) = r.classify(&plottracer_engine::figure_type::TODAYS, &p, stop)?;
                            let s = plottracer_engine::figure_type::suggest_graph_type(&plottracer_engine::figure_type::TODAYS, &own, &docling);
                            json!({ "own": own, "docling": docling, "type": s.type_id })
                        }
                        "detect" => Value::Array(r.detect_elements(&p, stop)?.iter().filter(|d| d.score >= 0.1).map(|d| json!({ "cls": d.cls, "box": boxed(&d.r#box), "score": d.score })).collect()),
                        "pictureAxes" => refused(r.read_picture_axes(&p, stop).map(|a| axes(&a))),
                        "regionWords" => refused(
                            r.read_region_words(&p, &rect(&input[1]), input[2] == true, stop)
                                .map(|w| Value::Array(w.iter().map(|w| json!({ "text": w.text, "bbox": boxed(&w.bbox) })).collect())),
                        ),
                        "band" => {
                            let band = Band {
                                rect: rect(&input[1]),
                                dividers: input[2].as_array().unwrap().iter().map(|d| (d["x"].as_f64().unwrap(), d["y"].as_f64().unwrap())).collect(),
                                along: if input[3] == "x" { Along::X } else { Along::Y },
                                axis_at: input[4].as_f64().unwrap(),
                                angle_radians: input[5].as_f64(),
                            };
                            refused(r.read_band(&p, &band, stop).map(|b| {
                                let rows: Vec<Value> = b.proposals.iter().map(|p| json!({ "categoryIndex": p.category_index, "text": p.text, "confidence": p.confidence })).collect();
                                json!({ "proposals": rows, "angleRadians": b.angle_radians })
                            }))
                        }
                        other => return Err(format!("{other} is not handled")),
                    })
                },
                || {},
            )
            .wait();
        let label = if name == "band" && c["input"][5].is_null() { "band, angle measured".into() } else { name.clone() };
        times.entry(label).or_default().push(t.elapsed().as_secs_f64() * 1000.0);
        let seen = by.entry(name.clone()).or_default();
        let mut here = BTreeMap::new();
        if let Err(e) = got.and_then(|got| worst(&c["output"], &got, "", "", &mut here)) {
            failures.push(format!("case {i} {name} {file}: {e}"));
        }
        if ["x0", "y0", "x1", "y1"].iter().any(|k| here.get(*k).is_some_and(|d| *d > BOX_PX)) {
            println!("case {i} {name} {file}: boxes differ by {here:?}");
            // The text finder's map is cut at 0.3, and the two builds of the runtime differ by up to 1e-4 there: a
            // pixel that close to the cut moves a word's box by one. Counted, and allowed once.
            if name == "regionWords" && here.values().all(|d| *d <= 1.0) {
                borderline += 1;
                continue;
            }
        }
        for (k, d) in here {
            let e = seen.entry(k).or_default();
            *e = e.max(d);
        }
    }
    if borderline > 1 {
        failures.push(format!("{borderline} figures have a word's box off by a pixel, more than one"));
    }
    for (name, keys) in &by {
        println!("{name}: largest differences {keys:?}");
        for (k, d) in keys {
            let limit = match k.as_str() {
                "x0" | "y0" | "x1" | "y1" | "tick" => BOX_PX,
                "confidence" => SHARE * 100.0,
                "own" | "docling" => 0.01,
                "score" => SHARE,
                _ => 0.0,
            };
            if *d > limit {
                failures.push(format!("{name}: {k} differs by {d}, more than {limit}"));
            }
        }
    }
    for (name, t) in &mut times {
        t.sort_by(f64::total_cmp);
        println!("{name}: {} times, median {:.0} ms, total {:.1} s", t.len(), t[t.len() / 2], t.iter().sum::<f64>() / 1000.0);
    }
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    status.lines().filter(|l| l.starts_with("VmHWM") || l.starts_with("VmRSS")).for_each(|l| println!("{l}"));
    assert!(failures.is_empty(), "{} of {} cases differ:\n{}", failures.len(), cases.len(), failures.join("\n"));
}
