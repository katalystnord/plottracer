mod common;
use common::*;
use plottracer_engine::segment_fill_run::*;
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

#[test]
fn matches_the_typescript() {
    replay("engine_segment_fill_run", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "runSegmentFill" => {
                let (d, w, h) = image(&i[0]);
                let max_points = if absent(&i[4]) { DEFAULT_MAX_POINTS } else { i[4].as_u64().unwrap() as usize };
                let region = if absent(&i[5]) {
                    None
                } else {
                    Some(Region { x: num(&i[5]["x"]), y: num(&i[5]["y"]), width: num(&i[5]["width"]), height: num(&i[5]["height"]) })
                };
                match run_segment_fill(&d, w, h, num(&i[1]), num(&i[2]), num(&i[3]), max_points, region) {
                    Err(e) => json!({ "error": e }),
                    Ok(s) => json!({
                        "points": s.points.iter().map(|p| json!({ "x": enc(p.x), "y": enc(p.y) })).collect::<Vec<_>>(),
                        "filled": s.filled,
                    }),
                }
            }
            _ => return None,
        })
    });
}
