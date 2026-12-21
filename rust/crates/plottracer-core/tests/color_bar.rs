mod common;
use common::*;
use plottracer_core::algorithms::color_bar::*;
use serde_json::{json, Value};

fn fnv(bytes: &[u8]) -> u32 {
    let mut h: u32 = 0x811c9dc5;
    for &b in bytes {
        h = (h ^ b as u32).wrapping_mul(0x01000193);
    }
    h
}

fn rgb(v: &Value) -> [f64; 3] {
    [num(&v[0]), num(&v[1]), num(&v[2])]
}

fn enc_rgb(c: [f64; 3]) -> Value {
    json!([enc(c[0]), enc(c[1]), enc(c[2])])
}

fn pt(v: &Value) -> Point2D {
    Point2D { x: num(&v["x"]), y: num(&v["y"]) }
}

fn enc_pt(p: Point2D) -> Value {
    json!({ "x": enc(p.x), "y": enc(p.y) })
}

fn samples(v: &Value) -> Vec<ColorBarSample> {
    v.as_array().unwrap().iter().map(|s| ColorBarSample { t: num(&s["t"]), rgb: rgb(&s["rgb"]), noise: num(&s["noise"]) }).collect()
}

fn enc_samples(s: &[ColorBarSample]) -> Value {
    Value::Array(s.iter().map(|s| json!({ "t": enc(s.t), "rgb": enc_rgb(s.rgb), "noise": enc(s.noise) })).collect())
}

fn refusal(r: Option<ColorBarRefusal>) -> Value {
    r.map(|r| json!(r.code())).unwrap_or(Value::Null)
}

fn band(b: &ColorBarBand) -> Value {
    json!({ "t": enc(b.t), "tLow": enc(b.t_low), "tHigh": enc(b.t_high), "distance": enc(b.distance) })
}

fn readings(s: &[ColorBarSample], qs: &Value, noises: &Value) -> Value {
    let noises: Vec<f64> = noises.as_array().unwrap().iter().map(num).collect();
    Value::Array(
        qs.as_array()
            .unwrap()
            .iter()
            .map(|q| {
                let q = rgb(q);
                let invert = match invert_color(s, q) {
                    None => Value::Null,
                    Some(r) => {
                        let mut v = band(&r.band);
                        v["rivals"] = Value::Array(r.rivals.iter().map(band).collect());
                        v
                    }
                };
                let lookup: Vec<Value> = noises.iter().map(|&n| lookup_color(s, q, n).map(enc).unwrap_or(Value::Null)).collect();
                json!({ "invert": invert, "lookup": lookup })
            })
            .collect(),
    )
}

fn colors(s: &[ColorBarSample], ts: &Value) -> Value {
    Value::Array(ts.as_array().unwrap().iter().map(|t| color_at_position(s, num(t)).map(enc_rgb).unwrap_or(Value::Null)).collect())
}

fn strip_result(r: &Result<ColorBarStrip, ColorBarRefusal>) -> Value {
    match r {
        Err(e) => json!({ "strip": null, "reason": e.code() }),
        Ok(s) => json!({
            "strip": { "samples": enc_samples(&s.samples), "from": enc_pt(s.from), "to": enc_pt(s.to), "thickness": enc(s.thickness) },
            "reason": null
        }),
    }
}

fn thickness(v: &Value) -> Option<f64> {
    if v.is_null() || v == "__undefined__" { None } else { Some(num(v)) }
}

#[test]
fn matches_the_typescript() {
    // 1e-9 relative: the same arithmetic in the same order; sampling and plateau indices are exact.
    replay("color_bar", 1e-9, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "png" => {
                let img = read_png(i["path"].as_str().unwrap());
                json!({ "width": img.width, "height": img.height, "hash": fnv(&img.data) })
            }
            "percentileOfSorted" => {
                let s: Vec<f64> = i["sorted"].as_array().unwrap().iter().map(num).collect();
                enc(percentile_of_sorted(&s, num(&i["p"])))
            }
            "medoidColor" => {
                let cs: Vec<[f64; 3]> = i["colors"].as_array().unwrap().iter().map(rgb).collect();
                medoid_color(&cs).map(enc_rgb).unwrap_or(Value::Null)
            }
            "colorDistance" => enc(color_distance(rgb(&i["a"]), rgb(&i["b"]))),
            "checkStripGeometry" => refusal(check_strip_geometry(pt(&i["from"]), pt(&i["to"]))),
            "stripFromCorners" => match strip_from_corners(pt(&i["a"]), pt(&i["b"])) {
                None => Value::Null,
                Some((f, t, th)) => json!({ "from": enc_pt(f), "to": enc_pt(t), "thickness": enc(th) }),
            },
            "positionOnStrip" => position_on_strip(pt(&i["from"]), pt(&i["to"]), pt(&i["point"])).map(enc).unwrap_or(Value::Null),
            "strip" => {
                let s = samples(&i["samples"]);
                json!({
                    "levels": count_color_levels(&s),
                    "check": refusal(check_strip_samples(&s)),
                    "colors": colors(&s, &i["ts"]),
                    "readings": readings(&s, &i["queries"], &i["noises"]),
                })
            }
            "sampleColorBar" => {
                let im = &i["image"];
                let data: Vec<u8> = im["data"].as_array().unwrap().iter().map(|v| num(v) as u8).collect();
                let (w, h) = (num(&im["width"]) as usize, num(&im["height"]) as usize);
                Value::Array(
                    i["variants"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|v| strip_result(&sample_color_bar(&data, w, h, pt(&v["from"]), pt(&v["to"]), thickness(&v["thickness"]))))
                        .collect(),
                )
            }
            "fixture" => {
                let img = read_png(i["path"].as_str().unwrap());
                let r = sample_color_bar(&img.data, img.width, img.height, pt(&i["from"]), pt(&i["to"]), thickness(&i["thickness"]));
                let (cols, reads) = match &r {
                    Ok(s) => (colors(&s.samples, &i["ts"]), readings(&s.samples, &i["queries"], &i["noises"])),
                    Err(_) => (Value::Null, Value::Null),
                };
                json!({ "result": strip_result(&r), "colors": cols, "readings": reads })
            }
            _ => return None,
        })
    });
}
