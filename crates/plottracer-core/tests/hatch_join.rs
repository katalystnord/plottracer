mod common;
use common::*;
use plottracer_core::algorithms::blob_detect::*;
use plottracer_core::algorithms::category_extent::CategoryAxis;
use plottracer_core::algorithms::hatch_join::*;
use plottracer_core::algorithms::segment_fill::Point2D;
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

fn blob(b: &Value) -> Blob {
    Blob {
        centroid: Point2D { x: num(&b["centroid"]["x"]), y: num(&b["centroid"]["y"]) },
        area: num(&b["area"]),
        diameter: num(&b["diameter"]),
        bbox: BlobBox { min_x: num(&b["bbox"]["minX"]), min_y: num(&b["bbox"]["minY"]), max_x: num(&b["bbox"]["maxX"]), max_y: num(&b["bbox"]["maxY"]) },
        members: b["members"].as_array().map(|m| m.iter().map(|v| num(v) as i32).collect()),
    }
}

fn summary(b: &Blob) -> Value {
    json!({
        "centroid": { "x": enc(b.centroid.x), "y": enc(b.centroid.y) },
        "area": enc(b.area),
        "diameter": enc(b.diameter),
        "bbox": { "minX": enc(b.bbox.min_x), "minY": enc(b.bbox.min_y), "maxX": enc(b.bbox.max_x), "maxY": enc(b.bbox.max_y) },
        "members": match &b.members {
            Some(m) => json!({ "n": m.len(), "hash": fnv(m.iter().map(|&k| k as u32)) }),
            None => json!("__undefined__"),
        },
    })
}

fn dividers(v: &Value) -> Option<Vec<f64>> {
    v.as_array().map(|a| a.iter().map(num).collect())
}

fn run(blobs: &[Blob], i: &Value) -> Value {
    let axis = CategoryAxis::parse(i["axis"].as_str().unwrap()).unwrap();
    let d = dividers(&i["dividers"]);
    let out = join_across_hatch(blobs, axis, d.as_deref());
    json!({ "blobs": out.blobs.iter().map(summary).collect::<Vec<_>>(), "joined": out.joined })
}

#[test]
fn matches_the_typescript() {
    replay("hatch_join", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "readPng" => {
                let img = read_png(i["png"].as_str().unwrap());
                json!({ "width": img.width, "height": img.height, "hash": fnv(img.data.iter().map(|&b| b as u32)) })
            }
            "joinAcrossHatch" => {
                let blobs: Vec<Blob> = i["blobs"].as_array().unwrap().iter().map(blob).collect();
                run(&blobs, i)
            }
            "joinAcrossHatchPng" => {
                let img = read_png(i["png"].as_str().unwrap());
                let mask = color_mask(&img, &i["rgb"], num(&i["tol"]));
                let opts = BlobDetectOptions { track_membership: true, min_diameter: Some(2.0), max_diameter: None };
                run(&detect_blobs(&mask, img.width, img.height, opts), i)
            }
            _ => return None,
        })
    });
}

/// What a white bar's color matches: the page, and the inside of every letter on it. Started over from each scrap,
/// this took minutes.
#[test]
fn a_mask_of_thousands_of_scraps_is_looked_through_once() {
    let square = |x: f64, y: f64, side: f64| Blob {
        centroid: Point2D { x: x + side / 2.0, y: y + side / 2.0 },
        area: side * side,
        diameter: side,
        bbox: BlobBox { min_x: x, min_y: y, max_x: x + side, max_y: y + side },
        members: None,
    };
    let mut blobs = vec![square(0.0, 0.0, 4000.0)];
    blobs.extend((0..6000).map(|i| square(f64::from(i % 100) * 40.0, f64::from(i / 100) * 40.0, 3.0)));
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || tx.send(join_across_hatch(&blobs, CategoryAxis::X, Some(&[0.0, 2000.0, 4000.0]))));
    let got = rx.recv_timeout(std::time::Duration::from_secs(15)).expect("still at it after 15 s");
    assert_eq!((got.joined, got.blobs.len()), (0, 6001));
}
