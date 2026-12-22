mod common;
use common::*;
use plottracer_core::model::math_functions::*;
use serde_json::{json, Value};

/// A number as the generator wrote it, with "-0" for negative zero.
fn n(v: &Value) -> f64 {
    if v.as_str() == Some("-0") { -0.0 } else { num(v) }
}


fn v2(v: &Value) -> Vec2 {
    [n(&v[0]), n(&v[1])]
}
fn m4(v: &Value) -> Mat2x2 {
    [n(&v[0]), n(&v[1]), n(&v[2]), n(&v[3])]
}
fn pts(v: &Value) -> Vec<Vec2> {
    v.as_array().unwrap().iter().map(v2).collect()
}
fn encs(xs: &[f64]) -> Value {
    Value::Array(xs.iter().map(|&x| enc(x)).collect())
}
fn circle(c: &Circle) -> Value {
    json!({ "x0": enc(c.x0), "y0": enc(c.y0), "radius": enc(c.radius) })
}

/// 1e-12 relative: atan2, sin and cos come from the platform's libm, which differs from V8's fdlibm in the last
/// place (measured: taninverse 1.5708674923384083 against 1.570867492338408). Everything else matches bit for bit.
#[test]
fn matches_the_typescript() {
    replay("math_functions", 1e-12, |c| {
        let i = &c.input;
        let a = |k: usize| n(&i[k]);
        Some(match c.fn_name.as_str() {
            "taninverse" => enc(taninverse(a(0), a(1))),
            "sqDist2d" => enc(sq_dist_2d(a(0), a(1), a(2), a(3))),
            "dist2d" => enc(dist_2d(a(0), a(1), a(2), a(3))),
            "det2x2" => enc(mat::det2x2(m4(&i[0]))),
            "inv2x2" => encs(&mat::inv2x2(m4(&i[0]))),
            "mult2x2" => encs(&mat::mult2x2(m4(&i[0]), m4(&i[1]))),
            "mult2x2Vec" => encs(&mat::mult2x2_vec(m4(&i[0]), v2(&i[1]))),
            "multVec2x2" => encs(&mat::mult_vec2x2(v2(&i[0]), m4(&i[1]))),
            "getCircleFrom3Pts" => {
                let p = pts(&i[0]);
                circle(&get_circle_from_3pts([p[0], p[1], p[2]]))
            }
            "fitCircle" => fit_circle(&pts(&i[0])).map_or(Value::Null, |c| circle(&c)),
            "circleFitResidual" => {
                let c = &i[1];
                enc(circle_fit_residual(&pts(&i[0]), &Circle { x0: n(&c["x0"]), y0: n(&c["y0"]), radius: n(&c["radius"]) }))
            }
            "fitEllipse" => fit_ellipse(&pts(&i[0])).map_or(Value::Null, |e| {
                json!({ "x0": enc(e.x0), "y0": enc(e.y0), "ax": enc(e.ax), "ay": enc(e.ay), "bx": enc(e.bx), "by": enc(e.by) })
            }),
            "normalizeAngleDeg" => enc(normalize_angle_deg(a(0))),
            "sineBetween" => enc(sine_between(a(0), a(1), a(2), a(3))),
            _ => return run_js(c),
        })
    });
}

/// A number written as its IEEE bit pattern (16 hex digits).
fn b(v: &Value) -> f64 {
    f64::from_bits(u64::from_str_radix(v.as_str().unwrap(), 16).unwrap())
}
fn bits(x: f64) -> Value {
    json!(format!("{:016x}", x.to_bits()))
}

fn run_js(c: &Case) -> Option<Value> {
    let i = &c.input;
    Some(match c.fn_name.as_str() {
        "js.hypot" => bits(js::hypot(b(&i[0]), b(&i[1]))),
        "js.round" => bits(js::round(b(&i[0]))),
        "js.numberToString" => json!(js::number_to_string(b(&i[0]))),
        "js.stringToNumber" => bits(js::string_to_number(i[0].as_str().unwrap())),
        "js.parseFloat" => bits(js::parse_float(i[0].as_str().unwrap())),
        "js.trim" => json!(js::trim(i[0].as_str().unwrap())),
        _ => return None,
    })
}

/// The JavaScript semantics are reproduced exactly: no tolerance.
#[test]
fn js_semantics_match_the_engine() {
    let cases = load("math_functions");
    let mut bad = Vec::new();
    for c in cases.iter().filter(|c| c.fn_name.starts_with("js.")) {
        let got = run_js(c).unwrap();
        let i = &c.input;
        if let Some(d) = diff(&c.output, &got, 0.0, "") {
            bad.push(format!("{} {}: {d}", c.fn_name, i));
        }
    }
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.join("\n"));
}
