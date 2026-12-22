mod common;
use common::*;
use plottracer_core::algorithms::blob_detect::*;
use plottracer_core::algorithms::category_axis_from_fragments::*;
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

fn enc_measured(m: Option<MeasuredCategoryAxis>) -> Value {
    match m {
        None => Value::Null,
        Some(m) => json!({
            "categoryAxis": if m.category_axis == CategoryAxis::X { "x" } else { "y" },
            "ratio": enc(m.ratio),
            "distinctAlongCategory": m.distinct_along_category,
            "distinctAcross": m.distinct_across,
        }),
    }
}

#[test]
fn matches_the_typescript() {
    replay("category_axis_from_fragments", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "constants" => json!([enc(MIN_EXTENT_RATIO), MIN_FRAGMENTS]),
            "fragmentEdgeTolerancePx" => enc(fragment_edge_tolerance_px(num(&i[0]), num(&i[1]))),
            "readPng" => {
                let img = read_png(i["png"].as_str().unwrap());
                json!({ "width": img.width, "height": img.height, "hash": fnv(img.data.iter().map(|&b| b as u32)) })
            }
            "measureCategoryAxisFromFragments" => {
                let boxes: Vec<FragmentBox> = i[0]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|b| FragmentBox { min_x: num(&b["minX"]), min_y: num(&b["minY"]), max_x: num(&b["maxX"]), max_y: num(&b["maxY"]) })
                    .collect();
                enc_measured(measure_category_axis_from_fragments(&boxes, num(&i[1])))
            }
            "measurePng" => {
                let img = read_png(i["png"].as_str().unwrap());
                let mask = color_mask(&img, &i["rgb"], num(&i["tol"]));
                let opts = BlobDetectOptions { min_diameter: Some(2.0), ..Default::default() };
                let boxes: Vec<FragmentBox> = detect_blobs(&mask, img.width, img.height, opts)
                    .iter()
                    .map(|b| FragmentBox { min_x: b.bbox.min_x, min_y: b.bbox.min_y, max_x: b.bbox.max_x, max_y: b.bbox.max_y })
                    .collect();
                enc_measured(measure_category_axis_from_fragments(&boxes, num(&i["tolPx"])))
            }
            _ => return None,
        })
    });
}
