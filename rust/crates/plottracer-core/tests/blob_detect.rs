mod common;
use common::*;
use plottracer_core::algorithms::blob_detect::*;
use plottracer_core::algorithms::segment_fill::Point2D;
use serde_json::{json, Value};

/// FNV-1a over 32-bit words, as the generator computes it.
fn fnv(values: impl IntoIterator<Item = u32>) -> u32 {
    let mut h: u32 = 2166136261;
    for v in values {
        h ^= v;
        h = h.wrapping_mul(16777619);
    }
    h
}

fn bits(s: &str) -> Vec<u8> {
    s.bytes().map(|b| b - b'0').collect()
}

/// The generator's mask recipe: pixels within Euclidean `tol` of `rgb`.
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

fn opt(v: &Value) -> Option<f64> {
    if v.is_null() || v.as_str() == Some("__undefined__") { None } else { Some(num(v)) }
}

fn detect_opts(v: &Value) -> BlobDetectOptions {
    BlobDetectOptions {
        track_membership: v["trackMembership"].as_bool().unwrap_or(false),
        min_diameter: opt(&v["minDiameter"]),
        max_diameter: opt(&v["maxDiameter"]),
    }
}

fn mc_opts(v: &Value) -> MarkerCentresOptions {
    MarkerCentresOptions { radius: opt(&v["radius"]), keep: opt(&v["keep"]), min_diameter: opt(&v["minDiameter"]) }
}

fn enc_point(p: &Point2D) -> Value {
    json!({ "x": enc(p.x), "y": enc(p.y) })
}

fn summary(b: &Blob) -> Value {
    json!({
        "centroid": enc_point(&b.centroid),
        "area": enc(b.area),
        "diameter": enc(b.diameter),
        "bbox": { "minX": enc(b.bbox.min_x), "minY": enc(b.bbox.min_y), "maxX": enc(b.bbox.max_x), "maxY": enc(b.bbox.max_y) },
        "members": match &b.members {
            Some(m) => json!({ "n": m.len(), "hash": fnv(m.iter().map(|&k| k as u32)) }),
            None => json!("__undefined__"),
        },
    })
}

fn centres_per_blob(mask: &[u8], w: usize, h: usize, detect: BlobDetectOptions, mc: MarkerCentresOptions) -> Value {
    Value::Array(
        detect_blobs(mask, w, h, detect)
            .iter()
            .map(|b| Value::Array(marker_centres(b, w, mc).iter().map(enc_point).collect()))
            .collect(),
    )
}

#[test]
fn matches_the_typescript() {
    let track = BlobDetectOptions { track_membership: true, ..Default::default() };
    replay("blob_detect", 0.0, |c| {
        let i = &c.input;
        let wh = || (num(&i["width"]) as usize, num(&i["height"]) as usize);
        Some(match c.fn_name.as_str() {
            "readPng" => {
                let img = read_png(i["png"].as_str().unwrap());
                json!({ "width": img.width, "height": img.height, "hash": fnv(img.data.iter().map(|&b| b as u32)) })
            }
            "detectBlobs" => {
                let (w, h) = wh();
                let blobs = detect_blobs(&bits(i["mask"].as_str().unwrap()), w, h, detect_opts(&i["opts"]));
                Value::Array(blobs.iter().map(summary).collect())
            }
            "markerCentres" => {
                let (w, h) = wh();
                centres_per_blob(&bits(i["mask"].as_str().unwrap()), w, h, track, mc_opts(&i["mc"]))
            }
            "markerCentresBare" => {
                let b = &i["blob"];
                let blob = Blob {
                    centroid: Point2D { x: num(&b["centroid"]["x"]), y: num(&b["centroid"]["y"]) },
                    area: num(&b["area"]),
                    diameter: num(&b["diameter"]),
                    bbox: BlobBox {
                        min_x: num(&b["bbox"]["minX"]),
                        min_y: num(&b["bbox"]["minY"]),
                        max_x: num(&b["bbox"]["maxX"]),
                        max_y: num(&b["bbox"]["maxY"]),
                    },
                    members: b["members"].as_array().map(|m| m.iter().map(|v| num(v) as i32).collect()),
                };
                Value::Array(marker_centres(&blob, num(&i["width"]) as usize, Default::default()).iter().map(enc_point).collect())
            }
            "detectBlobsPng" | "markerCentresPng" => {
                let img = read_png(i["png"].as_str().unwrap());
                let mask = color_mask(&img, &i["rgb"], num(&i["tol"]));
                let detect = BlobDetectOptions { track_membership: true, min_diameter: Some(2.0), max_diameter: None };
                if c.fn_name == "detectBlobsPng" {
                    Value::Array(detect_blobs(&mask, img.width, img.height, detect).iter().map(summary).collect())
                } else {
                    centres_per_blob(&mask, img.width, img.height, detect, mc_opts(&i["mc"]))
                }
            }
            _ => return None,
        })
    });
}
