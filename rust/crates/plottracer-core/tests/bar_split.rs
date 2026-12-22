mod common;
use common::*;
use plottracer_core::algorithms::bar_split::*;
use plottracer_core::algorithms::blob_detect::*;
use plottracer_core::algorithms::category_extent::CategoryAxis;
use serde_json::{json, Value};

fn fnv(values: impl IntoIterator<Item = u32>) -> u32 {
    let mut h: u32 = 2166136261;
    for v in values {
        h ^= v;
        h = h.wrapping_mul(16777619);
    }
    h
}

fn color_mask(img: &Image, rgb: &Value, tol: f64) -> Vec<u8> {
    let c: Vec<f64> = rgb.as_array().unwrap().iter().map(num).collect();
    img.data
        .chunks(4)
        .map(|p| {
            let (dr, dg, db) = (p[0] as f64 - c[0], p[1] as f64 - c[1], p[2] as f64 - c[2]);
            (dr * dr + dg * dg + db * db <= tol * tol) as u8
        })
        .collect()
}

fn opt(x: Option<f64>) -> Value {
    x.map(enc).unwrap_or(json!("__undefined__"))
}

fn enc_report(r: &SplitReport) -> Value {
    json!({
        "pieces": r.pieces.iter().map(|p| json!({
            "from": enc(p.from), "to": enc(p.to), "atFrom": enc(p.at_from), "atTo": enc(p.at_to),
            "min": opt(p.min), "max": opt(p.max), "columns": p.columns,
        })).collect::<Vec<_>>(),
        "emptyBands": r.empty_bands,
    })
}

fn enc_columns(cs: &[RunColumn]) -> Value {
    Value::Array(cs.iter().map(|c| json!({ "at": enc(c.at), "min": enc(c.min), "max": enc(c.max) })).collect())
}

fn axis(v: &Value) -> CategoryAxis {
    CategoryAxis::parse(v.as_str().unwrap()).unwrap()
}

#[test]
fn matches_the_typescript() {
    replay("bar_split", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "readPng" => {
                let img = read_png(i["png"].as_str().unwrap());
                json!({ "width": img.width, "height": img.height, "hash": fnv(img.data.iter().map(|&b| b as u32)) })
            }
            "splitRunAtDividers" => {
                let columns: Vec<RunColumn> = i["columns"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|c| RunColumn { at: num(&c["at"]), min: num(&c["min"]), max: num(&c["max"]) })
                    .collect();
                let dividers: Vec<f64> = i["dividers"].as_array().unwrap().iter().map(num).collect();
                let min_columns = i["options"]["minColumns"].as_f64().map(|m| m as usize);
                enc_report(&split_run_at_dividers(&columns, &dividers, SplitOptions { min_columns }))
            }
            "reconcileWithExpected" => {
                let empty: Vec<usize> = i["emptyBands"].as_array().unwrap().iter().map(|v| num(v) as usize).collect();
                let r = reconcile_with_expected(num(&i["found"]) as usize, &empty, num(&i["expected"]) as usize);
                json!({ "expected": r.expected, "found": r.found, "complete": r.complete, "emptyBands": r.empty_bands })
            }
            "runColumnsFromMembers" => {
                let members: Vec<i32> = i["members"].as_array().unwrap().iter().map(|v| num(v) as i32).collect();
                enc_columns(&run_columns_from_members(&members, num(&i["width"]) as usize, axis(&i["axis"])))
            }
            "splitBlobsPng" => {
                let img = read_png(i["png"].as_str().unwrap());
                let mask = color_mask(&img, &i["rgb"], num(&i["tol"]));
                let opts = BlobDetectOptions { track_membership: true, min_diameter: Some(4.0), max_diameter: None };
                let ax = axis(&i["axis"]);
                Value::Array(
                    detect_blobs(&mask, img.width, img.height, opts)
                        .iter()
                        .map(|b| {
                            let cols = run_columns_from_members(b.members.as_ref().unwrap(), img.width, ax);
                            let (lo, hi) = if ax == CategoryAxis::X { (b.bbox.min_x, b.bbox.max_x) } else { (b.bbox.min_y, b.bbox.max_y) };
                            let dividers: Vec<f64> = (0..4).map(|k| lo + ((hi - lo) * k as f64) / 3.0).collect();
                            json!({
                                "columns": { "n": cols.len(), "hash": fnv(cols.iter().flat_map(|c| [c.at as u32, c.min as u32, c.max as u32])) },
                                "split": enc_report(&split_run_at_dividers(&cols, &dividers, SplitOptions::default())),
                            })
                        })
                        .collect(),
                )
            }
            _ => return None,
        })
    });
}
