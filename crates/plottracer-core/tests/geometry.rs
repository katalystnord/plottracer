mod common;
use common::*;
use plottracer_core::algorithms::geometry::*;
use serde_json::{json, Value};

fn pts(v: &Value) -> Vec<Point2D> {
    v.as_array().unwrap().iter().map(|p| Point2D { x: num(&p["x"]), y: num(&p["y"]) }).collect()
}
fn nums(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(num).collect()
}
fn arr(v: &[f64]) -> Value {
    Value::Array(v.iter().map(|&x| enc(x)).collect())
}

#[test]
fn matches_the_typescript() {
    // exact: curvature uses pow(., 1.5) and the spline pow(., 3), and V8 and libm agree to the bit on these cases
    replay("geometry", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "GEOMETRY_ARC_SUBSTEPS" => json!(GEOMETRY_ARC_SUBSTEPS),
            "fitNaturalSpline" => {
                let s = fit_natural_spline(&nums(&i[0]));
                json!({ "values": arr(&s.values), "M": arr(&s.m) })
            }
            "evalSpline" => {
                let e = eval_spline(&fit_natural_spline(&nums(&i[0])), num(&i[1]));
                json!({ "value": enc(e.value), "d1": enc(e.d1), "d2": enc(e.d2) })
            }
            "computeGeometry" => match compute_geometry(&pts(&i[0]), i[1].as_bool().unwrap()) {
                None => Value::Null,
                Some(g) => json!({
                    "arcLength": enc(g.arc_length),
                    "area": enc(g.area),
                    "areaLabel": g.area_label,
                    "perPoint": g.per_point.iter().map(|p| json!({ "x": enc(p.x), "y": enc(p.y),
                        "cumulativeLength": enc(p.cumulative_length), "curvature": enc(p.curvature) })).collect::<Vec<_>>(),
                    "maxCurvature": { "value": enc(g.max_curvature.0), "index": g.max_curvature.1 },
                }),
            },
            "pointInPolygon" => {
                let p = &i[0];
                json!(point_in_polygon(Point2D { x: num(&p["x"]), y: num(&p["y"]) }, &pts(&i[1])))
            }
            "getGeometryPoints" => {
                let pixels: Vec<(f64, f64)> = i[0].as_array().unwrap().iter().map(|p| (num(&p[0]), num(&p[1]))).collect();
                let tuples: Option<Vec<Vec<Option<usize>>>> = i[1].as_array().map(|ts| {
                    ts.iter().map(|t| t.as_array().unwrap().iter().map(|m| m.as_u64().map(|k| k as usize)).collect()).collect()
                });
                let ax = &i[2];
                let (a, b, cc, d, e, f) = (num(&ax["a"]), num(&ax["b"]), num(&ax["c"]), num(&ax["d"]), num(&ax["e"]), num(&ax["f"]));
                let to_data = move |x: f64, y: f64| vec![a * x + b * y + e, cc * x + d * y + f];
                Value::Array(
                    get_geometry_points(&pixels, tuples.as_deref(), &to_data)
                        .iter()
                        .map(|p| json!({ "x": enc(p.x), "y": enc(p.y) }))
                        .collect(),
                )
            }
            _ => return None,
        })
    });
}
