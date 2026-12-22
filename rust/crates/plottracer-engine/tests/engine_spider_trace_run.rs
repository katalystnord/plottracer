mod common;
use common::*;
use plottracer_core::algorithms::color_filter::{ColorFilterMode, FilterRegion};
use plottracer_core::algorithms::spider_trace::SpiderTraceOptions;
use plottracer_core::model::axes::spider::SpiderAxes;
use plottracer_core::model::calibration::{CalValue, Calibration};
use plottracer_engine::spider_trace_run::*;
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
fn region_json(r: Option<FilterRegion>) -> Value {
    match r {
        None => Value::Null,
        Some(r) => json!({ "x": enc(r.x), "y": enc(r.y), "width": enc(r.width), "height": enc(r.height) }),
    }
}
fn s(v: &Value) -> Option<CalValue> {
    Some(CalValue::Str(v.as_str().unwrap().to_string()))
}
/// The generator's plain-data calibration: origin, centre, log, spokes [px, py, known, name].
fn axes(v: &Value) -> Option<SpiderAxes> {
    if v.is_null() {
        return None;
    }
    let mut cal = Calibration::new(Some(3));
    let e = Some(CalValue::Str(String::new()));
    cal.add_point(num(&v["origin"][0]), num(&v["origin"][1]), e.clone(), e.clone(), e);
    for sp in v["spokes"].as_array().unwrap() {
        cal.add_point(num(&sp[0]), num(&sp[1]), s(&sp[2]), s(&v["centre"]), s(&sp[3]));
    }
    let mut a = SpiderAxes::new();
    a.calibrate(&cal, v["log"].as_bool().unwrap());
    Some(a)
}

#[test]
fn matches_the_typescript() {
    replay("engine_spider_trace_run", 1e-9, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "runSpiderTrace" => {
                let (d, w, h) = image(&i[0]);
                let a = axes(&i[1]);
                let mut o = SpiderTraceOptions::default();
                let ov = &i[6];
                if !absent(ov) {
                    for (k, slot) in [("overshoot", &mut o.overshoot), ("step", &mut o.step), ("crossingMaxFraction", &mut o.crossing_max_fraction)] {
                        if !absent(&ov[k]) && !ov[k].is_null() {
                            *slot = num(&ov[k]);
                        }
                    }
                }
                let mode = if i[4].as_str() == Some("background") { ColorFilterMode::Background } else { ColorFilterMode::Foreground };
                match run_spider_trace(&d, w, h, a.as_ref(), rgb(&i[2]), num(&i[3]), mode, region(&i[5]).as_ref(), &o) {
                    Err(e) => json!({ "error": e }),
                    Ok(s) => json!({
                        "readings": s.readings.iter().map(|r| json!({
                            "index": r.index,
                            "name": r.name,
                            "point": r.point.map_or(Value::Null, |(x, y)| json!({ "x": enc(x), "y": enc(y) })),
                            "value": r.value.map_or(Value::Null, enc),
                            "reason": r.reason.map_or(Value::Null, |x| json!(x.as_str())),
                            "runs": r.runs.iter().map(|u| json!({ "fromPx": enc(u.from_px), "toPx": enc(u.to_px), "atPx": enc(u.at_px) })).collect::<Vec<_>>(),
                        })).collect::<Vec<_>>(),
                        "matched": s.matched,
                    }),
                }
            }
            "spiderBoxRegion" => {
                let a = axes(&i[0]);
                let over = if absent(&i[1]) { 0.15 } else { num(&i[1]) };
                region_json(spider_box_region(a.as_ref(), over))
            }
            _ => return None,
        })
    });
}
