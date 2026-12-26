mod common;
use plottracer_core::model::math_functions::js;
use common::*;
use plottracer_core::model::heatmap_grid::*;
use serde_json::{json, Value};

fn nums(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(num).collect()
}

fn encs(v: &[f64]) -> Value {
    Value::Array(v.iter().map(|x| enc(*x)).collect())
}

fn opt_list(v: Option<Vec<f64>>) -> Value {
    v.map_or(Value::Null, |v| encs(&v))
}

struct LogMap {
    v1: f64,
    v2: f64,
}

impl SpanMap for LogMap {
    fn to_param(&self, v: f64) -> f64 {
        js::ln(v / self.v1) / js::ln(self.v2 / self.v1)
    }
    fn to_value(&self, t: f64) -> f64 {
        self.v1 * js::pow(self.v2 / self.v1, t)
    }
}

struct NanMap;

impl SpanMap for NanMap {
    fn to_param(&self, _: f64) -> f64 {
        f64::NAN
    }
    fn to_value(&self, _: f64) -> f64 {
        f64::NAN
    }
}

fn map_of(kind: &Value, v1: f64, v2: f64) -> Option<Box<dyn SpanMap>> {
    match kind.as_str() {
        Some("log") => Some(Box::new(LogMap { v1, v2 })),
        Some("nan") => Some(Box::new(NanMap)),
        _ => None,
    }
}

#[test]
fn matches_the_typescript() {
    // Exact: the log map uses V8's Math.log and pow (math_functions::js), so every number is the TypeScript's to the bit.
    replay("heatmap_grid", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "checkDividers" => match check_dividers(&nums(&i[0])) {
                Ok(d) => json!({ "dividers": encs(&d), "reason": null }),
                Err(r) => json!({ "dividers": null, "reason": r.as_str() }),
            },
            "equalDividers" => opt_list(equal_dividers(num(&i[0]), num(&i[1]), num(&i[2]))),
            "moveDivider" => opt_list(move_divider(&nums(&i[0]), num(&i[1]), num(&i[2]))),
            "insertDivider" => opt_list(insert_divider(&nums(&i[0]), num(&i[1]))),
            "removeDivider" => opt_list(remove_divider(&nums(&i[0]), num(&i[1]))),
            "cellsOf" => cells_of(&nums(&i[0]), &nums(&i[1])).map_or(Value::Null, |cells| {
                cells
                    .iter()
                    .map(|c| json!({ "col": c.col, "row": c.row, "xMin": enc(c.x_min), "xMax": enc(c.x_max), "yMin": enc(c.y_min), "yMax": enc(c.y_max) }))
                    .collect()
            }),
            "cellIndexAt" => cell_index_at(&nums(&i[0]), &nums(&i[1]), num(&i[2]), num(&i[3]))
                .map_or(Value::Null, |(col, row)| json!({ "col": col, "row": row })),
            "isPositionOnKey" => json!(is_position_on_key(num(&i[0]))),
            "gridParamsFrom" | "dividersFromParams" => {
                let (v1, v2) = (num(&i[1]), num(&i[2]));
                let map = map_of(&i[3], v1, v2);
                let f = if c.fn_name == "gridParamsFrom" { grid_params_from } else { dividers_from_params };
                opt_list(f(&nums(&i[0]), v1, v2, map.as_deref()))
            }
            _ => return None,
        })
    });
}
