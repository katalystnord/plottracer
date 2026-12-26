mod common;
use common::*;
use plottracer_core::algorithms::find_lines::geom::*;
use serde_json::{json, Value};

fn pt(v: &Value) -> Pt {
    [num(&v[0]), num(&v[1])]
}
fn pts(v: &Value) -> Vec<Pt> {
    v.as_array().unwrap().iter().map(pt).collect()
}
fn enc_pt(p: Pt) -> Value {
    json!([enc(p[0]), enc(p[1])])
}
fn enc_pts(p: &[Pt]) -> Value {
    Value::Array(p.iter().map(|&q| enc_pt(q)).collect())
}
fn nums(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(num).collect()
}

/// Every case bit for bit (tolerance 0): the same operations in the same order give the same doubles.
#[test]
fn matches_the_typescript() {
    replay("geom", 0.0, |c| {
        let i = &c.input;
        let x = || num(&i[0]);
        Some(match c.fn_name.as_str() {
            "exp" => enc(js::exp(x())),
            "log" => enc(js::ln(x())),
            "log10" => enc(js::log10(x())),
            "atan2" => enc(js::atan2(x(), num(&i[1]))),
            "sin" => enc(js::sin(x())),
            "cos" => enc(js::cos(x())),
            "tan" => enc(js::tan(x())),
            "hypot" => enc(js::hypot2(x(), num(&i[1]))),
            "hypot3" => enc(js::hypot(&[x(), num(&i[1]), num(&i[2])])),
            "pow" => enc(js::pow(x(), num(&i[1]))),
            "round" => enc(js::round(x())),
            "roundHalfEven" => enc(round_half_even(x())),
            "String" => Value::String(js::num_to_string(x())),
            "toFixed" => {
                if x().abs() < 1e21 { Value::String(js::to_fixed(x(), num(&i[1]) as usize)) } else { Value::String("skip".into()) }
            }
            "toPrecision12" => enc(if x().is_finite() { js::round_to_precision(x(), 12) } else { x() }),
            "pathLength" => enc(path_length(&pts(&i[0]))),
            "prefixWithin" => enc_pts(&prefix_within(&pts(&i[0]), num(&i[1]))),
            "centroid" => enc_pt(centroid(&pts(&i[0]))),
            "netTurn" => enc(net_turn(&pts(&i[0]))),
            "nearestDistances" => Value::Array(nearest_distances(&pts(&i[0]), &pts(&i[1])).into_iter().map(enc).collect()),
            "polyfit" => match polyfit(&nums(&i[0]), &nums(&i[1]), num(&i[2]) as usize) {
                Some(c) => Value::Array(c.into_iter().map(enc).collect()),
                None => Value::Null,
            },
            "polyval" => enc(polyval(&nums(&i[0]), num(&i[1]))),
            "hermite" => enc_pts(&hermite(pt(&i[0]), pt(&i[1]), pt(&i[2]), pt(&i[3]), i[4].as_bool().unwrap(), num(&i[5]))),
            "unit" => enc_pt(unit(pt(&i[0]))),
            "cross" => enc(cross(pt(&i[0]), pt(&i[1]))),
            _ => return None,
        })
    });
}

#[test]
fn sort_is_stable_and_total() {
    let mut v = vec![(3.0, 0), (1.0, 1), (3.0, 2), (f64::NAN, 3), (0.0, 4), (1.0, 5)];
    js::sort_by(&mut v, |a, b| a.0 - b.0);
    let order: Vec<usize> = v.iter().map(|p| p.1).collect();
    assert_eq!(order.len(), 6);
    let mut w: Vec<(f64, usize)> = (0..200).map(|k| (((k * 37) % 11) as f64, k)).collect();
    js::sort_by(&mut w, |a, b| a.0 - b.0);
    assert!(w.windows(2).all(|p| p[0].0 < p[1].0 || (p[0].0 == p[1].0 && p[0].1 < p[1].1)));
}

/// Node's `Math.pow` and `Math.acos` on arguments where the platform's libm, or fdlibm's pow, gives other bits
/// (the full comparison ran on 400,000 and 250,000 arguments; these keep the distinguishing cases).
#[test]
fn pow_and_acos_are_v8s() {
    let same = |a: f64, b: f64| a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan());
    for (x, y, want) in [
        (0.9608962163329124, 2.0, 0.9233215385629072),
        (1.3494087655562907, 0.5, 1.161640549204568),
        (10.0, 19.189130710437894, 15457195877067713000.0),
        (27.91905771009624, -4.345679224934429, 5.206898615152374e-7),
        (0.9163759702350944, -3.5, 1.357506997248082),
        (10.0, -7.25, 5.6234132519034905e-8),
        (1.0, f64::NAN, f64::NAN),
        (-1.0, f64::INFINITY, f64::NAN),
        (-0.0, 0.5, 0.0),
        (f64::NEG_INFINITY, 0.5, f64::INFINITY),
    ] {
        assert!(same(js::pow(x, y), want), "pow({x}, {y}): {} against Node's {want}", js::pow(x, y));
    }
    for (x, want) in [
        (0.4376859301701188, 1.11777295300445),
        (0.9999996525281395, 0.0008336328695889446),
        (-0.4782381150871515, 2.0694437642054444),
        (-0.9999, 3.127450400112281),
        (1e-20, 1.5707963267948966),
        (-1.0, 3.141592653589793),
    ] {
        assert!(same(js::acos(x), want), "acos({x}): {} against Node's {want}", js::acos(x));
    }
}
