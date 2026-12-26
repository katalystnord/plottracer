mod common;
use common::*;
use plottracer_core::algorithms::color_filter::{ColorFilterMode, FilterRegion};
use plottracer_engine::color_trace_run::*;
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
    replay("engine_color_trace_run", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "runColorTrace" => {
                let (d, w, h) = image(&i[0]);
                let max_points = if absent(&i[5]) { DEFAULT_MAX_POINTS } else { i[5].as_u64().unwrap() as usize };
                match run_color_trace(&d, w, h, rgb(&i[1]), num(&i[2]), mode(&i[3]), region(&i[4]).as_ref(), max_points) {
                    Err(e) => json!({ "error": e }),
                    Ok(s) => json!({
                        "points": s.points.iter().map(|p| json!({ "x": enc(p.x), "y": enc(p.y) })).collect::<Vec<_>>(),
                        "matched": s.matched,
                    }),
                }
            }
            "tracingADifferentColour" => json!(tracing_a_different_colour(rgb(&i[0]), rgb(&i[1]), i[2].as_u64().unwrap() as usize)),
            "pickedColourAdopts" => json!(picked_colour_adopts(i[0].as_u64().unwrap() as usize)),
            _ => return None,
        })
    });
}
