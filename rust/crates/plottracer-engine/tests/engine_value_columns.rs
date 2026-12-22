//! Replays rust/golden/data/engine_value_columns.json: value column names and cells for every graph type, read
//! through real axes. Values compare at 1e-9 relative.

mod common;

use common::{enc, num, replay, Case};
use plottracer_core::model::calibration::{CalValue, Calibration};
use plottracer_core::model::date_conversion::{Clock, Utc};
use plottracer_engine::axes_type_configs::{config_by_id, BuildAxesContext, DataPointView, StrMap};
use plottracer_engine::value_columns::*;
use serde_json::{json, Value};

fn str_map(v: &Value) -> StrMap {
    v.as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string())).collect()
}

fn names(v: &Value) -> Vec<String> {
    v.as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect()
}

fn run(c: &Case) -> Option<Value> {
    let i = &c.input;
    let cfg = config_by_id(i["id"].as_str().unwrap())?;
    let mut cal = Calibration::new(Some(i["dims"].as_u64().unwrap() as usize));
    let s = |v: &Value| v.as_str().map(|t| CalValue::Str(t.to_string()));
    for p in i["points"].as_array().unwrap() {
        cal.add_point(num(&p[0]), num(&p[1]), s(&p[2]), s(&p[3]), s(&p[4]));
    }
    let zone = Utc;
    let clock = Clock::new(0.0, &zone);
    let (options, globals) = (str_map(&i["options"]), str_map(&i["globals"]));
    let ctx = BuildAxesContext { global_values: &globals, options: &options, image_height: 500.0, clock: &clock };
    let axes = cfg.build_axes(&mut cal, &ctx).ok()?;
    Some(match c.fn_name.as_str() {
        "isReshaped" => json!(is_reshaped(&cfg, &names(&i["slotNames"]))),
        "valueColumnNames" => {
            let with = i["withAxes"].as_bool().unwrap();
            json!(value_column_names(&cfg, &names(&i["slotNames"]), if with { Some(&axes) } else { None }))
        }
        "valueCells" => {
            let tuple: Vec<Option<DataPointView>> = i["tuple"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| (!p.is_null()).then(|| DataPointView { px: num(&p["px"]), py: num(&p["py"]), data: p["data"].as_array().map(|d| d.iter().map(num).collect()) }))
                .collect();
            let slots = i["slotNames"].as_array().map(|_| names(&i["slotNames"]));
            let apex = (!i["apex"].is_null()).then(|| (num(&i["apex"]["x"]), num(&i["apex"]["y"])));
            let stack = (!i["stackBase"].is_null()).then(|| num(&i["stackBase"]));
            let cells = value_cells(&cfg, &tuple, &axes, slots.as_deref(), apex, stack);
            Value::Array(cells.into_iter().map(|v| v.map_or(Value::Null, enc)).collect())
        }
        _ => return None,
    })
}

#[test]
fn value_columns_match_the_typescript() {
    replay("engine_value_columns", 1e-9, run);
}
