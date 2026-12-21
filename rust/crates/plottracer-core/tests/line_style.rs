mod common;
use common::*;
use plottracer_core::algorithms::line_style::*;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

fn opt_num(v: &Value) -> Option<f64> {
    if v.is_null() { None } else { Some(num(v)) }
}
fn nums(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(num).collect()
}
fn rgb(v: &Value) -> Rgb {
    [num(&v[0]), num(&v[1]), num(&v[2])]
}
fn pts(v: &Value) -> Vec<[f64; 2]> {
    v.as_array().unwrap().iter().map(|p| [num(&p[0]), num(&p[1])]).collect()
}
fn style(v: &Value) -> LineStyle {
    LineStyle {
        solid: v["solid"].as_bool().unwrap(),
        two_kinds: v["twoKinds"].as_bool(),
        period: opt_num(&v["period"]),
        duty: opt_num(&v["duty"]),
        marks: num(&v["marks"]) as usize,
    }
}
fn enc_opt(x: Option<f64>) -> Value {
    x.map_or(Value::Null, enc)
}
fn enc_style(s: &LineStyle) -> Value {
    json!({ "solid": s.solid, "twoKinds": s.two_kinds, "period": enc_opt(s.period), "duty": enc_opt(s.duty), "marks": s.marks })
}
fn enc_nums(v: &[f64]) -> Value {
    Value::Array(v.iter().map(|&x| enc(x)).collect())
}
pub fn fnv(data: &[u8]) -> u32 {
    let mut h: u32 = 0x811c9dc5;
    for &b in data {
        h = (h ^ b as u32).wrapping_mul(0x01000193);
    }
    h
}

/// Integers, booleans and the styles' floats bit for bit (tolerance 0): the same arithmetic in the same order.
#[test]
fn matches_the_typescript() {
    let images: RefCell<HashMap<String, Rc<Image>>> = RefCell::new(HashMap::new());
    let img = |p: &Value| -> Rc<Image> {
        let p = p.as_str().unwrap().to_string();
        images.borrow_mut().entry(p.clone()).or_insert_with(|| Rc::new(read_png(&p))).clone()
    };
    replay("line_style", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "checksum" => {
                let m = img(&i[0]);
                json!({ "w": m.width, "h": m.height, "fnv": fnv(&m.data) })
            }
            "paperColour" => {
                let m = img(&i[0]);
                enc_nums(&paper_colour(&m.data, m.width, m.height))
            }
            "styleOfSample" | "runsAlong" | "styleAlong" | "inkTest" => {
                let m = img(&i[0]);
                let ink = ink_test(&m.data, m.width, m.height, rgb(&i[1]), rgb(&i[2]));
                match c.fn_name.as_str() {
                    "styleOfSample" => {
                        let b = &i[3];
                        let sb = SampleBox { x0: num(&b["x0"]), y0: num(&b["y0"]), x1: num(&b["x1"]), y1: num(&b["y1"]) };
                        style_of_sample(sb, &ink).map_or(Value::Null, |s| enc_style(&s))
                    }
                    "runsAlong" => {
                        let r = runs_along(&pts(&i[3]), &ink);
                        json!({ "on": enc_nums(&r.on), "off": enc_nums(&r.off), "startsOn": r.starts_on, "allOn": enc_nums(&r.all_on), "length": enc(r.length) })
                    }
                    "styleAlong" => enc_style(&style_along(&pts(&i[3]), &ink)),
                    _ => Value::Array(pts(&i[3]).iter().map(|p| Value::Bool(ink(p[0], p[1]))).collect()),
                }
            }
            "styleOfRuns" => {
                let r = &i[0];
                let (on, off) = (nums(&r["on"]), nums(&r["off"]));
                let all_on = r.get("allOn").map(nums);
                let length = r.get("length").map(num);
                enc_style(&style_of_runs(RunsInput { on: &on, off: &off, all_on: all_on.as_deref(), length }))
            }
            "styleDistance" => enc(style_distance(&style(&i[0]), &style(&i[1]))),
            "assignStyles" => {
                let lines: Vec<LineStyle> = i[0].as_array().unwrap().iter().map(style).collect();
                let entries: Vec<Option<LineStyle>> = i[1].as_array().unwrap().iter().map(|e| if e.is_null() { None } else { Some(style(e)) }).collect();
                Value::Array(assign_styles(&lines, &entries).into_iter().map(|e| e.map_or(Value::Null, |k| json!(k))).collect())
            }
            "stylesDistinct" => {
                let e: Vec<LineStyle> = i[0].as_array().unwrap().iter().map(style).collect();
                Value::Bool(match opt_num(&i[1]) {
                    Some(m) => styles_distinct(&e, m),
                    None => styles_distinct_default(&e),
                })
            }
            _ => return None,
        })
    });
}
