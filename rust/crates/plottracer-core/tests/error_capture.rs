mod common;
use common::*;
use plottracer_core::algorithms::error_bar::*;
use plottracer_core::algorithms::error_capture::*;
use serde_json::{json, Value};

fn pt(v: &Value) -> Point2D {
    Point2D { x: num(&v["x"]), y: num(&v["y"]) }
}
fn pt_json(p: Point2D) -> Value {
    json!({ "x": enc(p.x), "y": enc(p.y) })
}
fn role(v: &Value) -> ErrorRole {
    ErrorRole::parse(v.as_str().unwrap()).unwrap()
}
fn role_json(r: Option<ErrorRole>) -> Value {
    r.map_or(Value::Null, |r| json!(r.as_str()))
}

/// The generator's test axes (error_capture.gen.ts, makeAxes), the same arithmetic.
struct Axes {
    kind: String,
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    e: f64,
    f: f64,
}
impl DataPixelMapping for Axes {
    fn pixel_to_data(&self, x: f64, y: f64) -> Vec<f64> {
        match self.kind.as_str() {
            "affine" => vec![self.a * x + self.b * y + self.e, self.c * x + self.d * y + self.f],
            "logy" => vec![self.a * x + self.e, 10f64.powf(self.d * y + self.f)],
            "stub" => vec![self.a * x + self.e, self.d * y + self.f],
            "oneD" => vec![self.c * x + self.d * y + self.f],
            _ => vec![f64::NAN, 1.0],
        }
    }
    fn data_to_pixel(&self, u: f64, v: f64) -> Point2D {
        match self.kind.as_str() {
            "affine" => {
                let det = self.a * self.d - self.b * self.c;
                Point2D {
                    x: (self.d * (u - self.e) - self.b * (v - self.f)) / det,
                    y: (-self.c * (u - self.e) + self.a * (v - self.f)) / det,
                }
            }
            "logy" => Point2D { x: (u - self.e) / self.a, y: (v.log10() - self.f) / self.d },
            "stub" => Point2D { x: 0.0, y: 0.0 },
            "oneD" => Point2D { x: self.a * u + self.e, y: self.b * u + self.e },
            _ => Point2D { x: 1.0, y: 1.0 },
        }
    }
}

#[test]
fn matches_the_typescript() {
    // 1e-9: the log-y test axes go through pow/log10, whose last bit differs between V8 and libm.
    replay("error_capture", 1e-9, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "oppositeRole" => json!(opposite_role(role(&i[0])).as_str()),
            "freeAxisFor" => json!(free_axis_for(role(&i[0])).to_string()),
            "roleFromDrag" => role_json(role_from_drag(pt(&i[0]), pt(&i[1]))),
            "mirrorCap" => pt_json(mirror_cap(pt(&i[0]), pt(&i[1]))),
            "constrainCap" => {
                pt_json(constrain_cap(pt(&i[0]), pt(&i[1]), if i[2].is_null() { None } else { Some(pt(&i[2])) }))
            }
            "capFreeDirection" => {
                let s = &i[0];
                let axes = Axes {
                    kind: s["kind"].as_str().unwrap().into(),
                    a: num(&s["a"]),
                    b: num(&s["b"]),
                    c: num(&s["c"]),
                    d: num(&s["d"]),
                    e: num(&s["e"]),
                    f: num(&s["f"]),
                };
                cap_free_direction(&axes, pt(&i[1]), role(&i[2])).map_or(Value::Null, pt_json)
            }
            "nearestPixel" => {
                let cands: Vec<Point2D> = i[0].as_array().unwrap().iter().map(pt).collect();
                let skip: Option<Vec<bool>> =
                    i[3].as_array().map(|a| a.iter().map(|b| b.as_bool().unwrap()).collect());
                let f = |k: usize| skip.as_ref().unwrap()[k];
                let skip_fn: Option<&dyn Fn(usize) -> bool> = if skip.is_some() { Some(&f) } else { None };
                match nearest_pixel(&cands, pt(&i[1]), num(&i[2]), skip_fn) {
                    None => Value::Null,
                    Some((k, p)) => json!({ "index": k, "point": pt_json(p) }),
                }
            }
            "errorSeriesName" => json!(error_series_name(i[0].as_str().unwrap(), role(&i[1]))),
            "errorSeriesBase" => json!(error_series_base(i[0].as_str().unwrap(), role(&i[1]))),
            _ => return None,
        })
    });
}
