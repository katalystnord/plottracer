mod common;
use common::*;
use plottracer_core::model::banded_axis::*;
use serde_json::{json, Value};

fn undef() -> Value {
    Value::String("__undefined__".into())
}

pub fn pt(v: &Value) -> CategoryAxisPoint {
    CategoryAxisPoint { x: num(&v["x"]), y: num(&v["y"]) }
}

pub fn enc_pt(p: &CategoryAxisPoint) -> Value {
    json!({ "x": enc(p.x), "y": enc(p.y) })
}

fn nums(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(num).collect()
}

fn encs(v: &[f64]) -> Value {
    Value::Array(v.iter().map(|x| enc(*x)).collect())
}

fn conv(v: &Value) -> TickConvention {
    TickConvention::parse(v.as_str().unwrap()).unwrap()
}

fn opt_usize(v: Option<usize>) -> Value {
    v.map_or(Value::Null, |i| json!(i))
}

fn state(b: &BandedAxis) -> Value {
    json!({
        "edges": b.get_edges().map_or(Value::Null, |e| json!([enc_pt(&e[0]), enc_pt(&e[1])])),
        "hasGeometry": b.has_geometry(),
        "convention": b.get_convention().as_str(),
        "count": enc(b.get_count()),
        "ticks": encs(b.get_tick_params()),
        "tickPoints": b.get_tick_points().iter().map(enc_pt).collect::<Vec<_>>(),
        "dividers": encs(&b.get_divider_params()),
        "dividerPoints": b.get_divider_points().iter().map(enc_pt).collect::<Vec<_>>(),
        "adjusted": b.has_adjustments(),
        "stale": b.ticks_are_stale(),
    })
}

fn apply(b: &mut BandedAxis, op: &str, a: &[Value]) -> Value {
    match op {
        "setEdges" => json!(b.set_edges(pt(&a[0]), pt(&a[1]))),
        "moveEdges" => json!(b.move_edges(pt(&a[0]), pt(&a[1]))),
        // the TypeScript refuses a string that names no convention; the Rust type cannot hold one
        "setConvention" => match TickConvention::parse(a[0].as_str().unwrap()) {
            Some(c) => json!(b.set_convention(c)),
            None => json!(false),
        },
        "setCount" => json!(b.set_count(num(&a[0]))),
        "clearBands" => {
            b.clear_bands();
            undef()
        }
        "regenerate" => json!(b.regenerate()),
        "restoreTickParams" => json!(b.restore_tick_params(&nums(&a[0]), a.get(1).and_then(|v| v.as_bool()).unwrap_or(false))),
        "moveTick" => json!(b.move_tick(num(&a[0]), pt(&a[1]))),
        "bandIndexAt" => opt_usize(b.band_index_at(pt(&a[0]))),
        "bandCoordinateAt" => b.band_coordinate_at(pt(&a[0])).map_or(Value::Null, enc),
        other => panic!("unknown op {other}"),
    }
}

#[test]
fn matches_the_typescript() {
    // 1e-9: projections and interpolations are computed; refusals, indexes and flags compare exactly.
    replay("banded_axis", 1e-9, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "tickCountFor" => json!(tick_count_for(conv(&i[0]), num(&i[1]))),
            "generateTickParams" => encs(&generate_tick_params(conv(&i[0]), num(&i[1]))),
            "dividerParamsFrom" => encs(&divider_params_from(conv(&i[0]), &nums(&i[1]))),
            "bandIndexForParam" => opt_usize(band_index_for_param(num(&i[0]), &nums(&i[1]))),
            "bandCoordinateForParam" => band_coordinate_for_param(num(&i[0]), &nums(&i[1])).map_or(Value::Null, enc),
            "bandIndexIn" => {
                let policy = if i[2] == "clamp" { Outside::Clamp } else { Outside::Refuse };
                opt_usize(band_index_in(&nums(&i[0]), num(&i[1]), policy))
            }
            "paramOfSpan" => enc(param_of_span(num(&i[0]), num(&i[1]), num(&i[2]))),
            "valueOfSpan" => enc(value_of_span(num(&i[0]), num(&i[1]), num(&i[2]))),
            "pointAtParam" => enc_pt(&point_at_param(&[pt(&i[0][0]), pt(&i[0][1])], num(&i[1]))),
            "paramAtPoint" => enc(param_at_point(&[pt(&i[0][0]), pt(&i[0][1])], pt(&i[1]))),
            "edgesFromClicks" => {
                let clicked = CategoryClicks::parse(i[4].as_str().unwrap()).unwrap();
                let e = edges_from_clicks(pt(&i[0]), pt(&i[1]), num(&i[2]), conv(&i[3]), clicked);
                json!([enc_pt(&e[0]), enc_pt(&e[1])])
            }
            "sequence" => {
                let mut b = BandedAxis::new();
                let mut out = vec![json!({ "ret": undef(), "state": state(&b) })];
                for o in i.as_array().unwrap() {
                    let ret = apply(&mut b, o["op"].as_str().unwrap(), o["args"].as_array().unwrap());
                    out.push(json!({ "ret": ret, "state": state(&b) }));
                }
                Value::Array(out)
            }
            _ => return None,
        })
    });
}
