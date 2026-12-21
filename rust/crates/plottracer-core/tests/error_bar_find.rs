mod common;
use common::*;
use plottracer_core::algorithms::error_bar_find::*;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::HashMap;

fn pt(v: &Value) -> Point2D {
    Point2D { x: num(&v["x"]), y: num(&v["y"]) }
}
fn rgb(v: &Value) -> Rgb {
    [num(&v[0]), num(&v[1]), num(&v[2])]
}
fn end_json(e: &ErrorEnd) -> Value {
    match e {
        ErrorEnd::Found { end, capped } => {
            json!({ "kind": "found", "capped": capped, "end": { "x": enc(end.x), "y": enc(end.y) } })
        }
        ErrorEnd::Absent { why } => json!({ "kind": "absent", "why": why.as_str() }),
    }
}

/// The generator's synthetic figure (error_bar_find.gen.ts, paint): shapes painted in order over white.
fn inside(s: &Value, x: f64, y: f64) -> bool {
    let f = |k: &str| num(&s[k]);
    match s["k"].as_str().unwrap() {
        "disc" => ((x - f("cx")) * (x - f("cx")) + (y - f("cy")) * (y - f("cy"))).sqrt() <= f("r"),
        "ring" => (((x - f("cx")) * (x - f("cx")) + (y - f("cy")) * (y - f("cy"))).sqrt() - f("r")).abs() <= f("w"),
        "vbar" => (x - f("cx")).abs() <= f("half") && y >= f("y0") && y <= f("y1"),
        "hbar" => (y - f("cy")).abs() <= f("half") && x >= f("x0") && x <= f("x1"),
        "rect" => x >= f("x0") && x <= f("x1") && y >= f("y0") && y <= f("y1"),
        "hline" => (y - f("y")).abs() <= f("half"),
        other => panic!("shape {other}"),
    }
}
fn paint(spec: &Value) -> Image {
    let (w, h) = (spec["w"].as_u64().unwrap() as usize, spec["h"].as_u64().unwrap() as usize);
    let mut data = vec![255u8; w * h * 4];
    for op in spec["ops"].as_array().unwrap() {
        let c = &op["color"];
        for y in 0..h {
            for x in 0..w {
                if inside(&op["shape"], x as f64 + 0.5, y as f64 + 0.5) {
                    let k = (y * w + x) * 4;
                    for j in 0..3 {
                        data[k + j] = c[j].as_u64().unwrap() as u8;
                    }
                    data[k + 3] = 255;
                }
            }
        }
    }
    Image { width: w, height: h, data }
}

#[test]
fn matches_the_typescript() {
    let cache: RefCell<HashMap<String, std::rc::Rc<Image>>> = RefCell::new(HashMap::new());
    let image = |v: &Value| -> std::rc::Rc<Image> {
        let key = v.to_string();
        if let Some(i) = cache.borrow().get(&key) {
            return i.clone();
        }
        let img = std::rc::Rc::new(match v {
            Value::String(path) => read_png(path),
            spec => paint(spec),
        });
        cache.borrow_mut().insert(key, img.clone());
        img
    };
    replay("error_bar_find", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "checksum" => {
                let im = image(&i[0]);
                let sum: f64 = im.data.iter().enumerate().map(|(k, &b)| b as f64 * ((k % 251) + 1) as f64).sum();
                json!({ "width": im.width, "height": im.height, "sum": sum })
            }
            "findErrorEnd" => {
                let im = image(&i[0]);
                let r = RasterImage { data: &im.data, width: im.width, height: im.height };
                end_json(&find_error_end(&r, pt(&i[1]), pt(&i[2]), rgb(&i[3]), num(&i[4])))
            }
            "findErrorEnds" => {
                let im = image(&i[0]);
                let r = RasterImage { data: &im.data, width: im.width, height: im.height };
                let e = find_error_ends(&r, pt(&i[1]), pt(&i[2]), rgb(&i[3]), num(&i[4]), num(&i[5]));
                json!([end_json(&e[0]), end_json(&e[1])])
            }
            _ => return None,
        })
    });
}
