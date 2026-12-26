mod common;
use common::*;
use plottracer_core::algorithms::blob_detect::BlobDetectOptions;
use plottracer_core::algorithms::color_filter::{ColorFilterMode, FilterRegion};
use plottracer_engine::blob_detect_run::*;
use serde_json::{json, Value};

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
fn mode(v: &Value) -> ColorFilterMode {
    if v.as_str() == Some("background") { ColorFilterMode::Background } else { ColorFilterMode::Foreground }
}

#[test]
fn matches_the_typescript() {
    replay("engine_blob_detect_run", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "runBlobDetect" => {
                let (d, w, h) = image(&i[0]);
                let o = &i[5];
                let opts = if absent(o) {
                    BlobDetectOptions::default()
                } else {
                    BlobDetectOptions { track_membership: false, min_diameter: opt(&o["minDiameter"]), max_diameter: opt(&o["maxDiameter"]) }
                };
                match run_blob_detect(&d, w, h, rgb(&i[1]), num(&i[2]), mode(&i[3]), region(&i[4]).as_ref(), opts) {
                    Err(e) => json!({ "error": e }),
                    Ok(s) => json!({
                        "points": s.points.iter().map(|p| json!({ "x": enc(p.x), "y": enc(p.y) })).collect::<Vec<_>>(),
                        "matched": s.matched,
                        "blobs": s.blobs,
                    }),
                }
            }
            _ => return None,
        })
    });
}
