//! Replays golden/data/engine_axes_type_configs.json: every graph-type declaration as data, and every
//! function-valued field on seeded and realistic calibrations. Everything compares exactly, readings
//! through the axes bit for bit and everything the user reads character for character.

mod common;

use common::{enc, num, replay, without_breaks, Case};
use plottracer_core::model::calibration::{CalValue, Calibration};
use plottracer_core::model::date_conversion::{Clock, Utc};
use plottracer_core::model::plot_data_axes::AnyAxes;
use plottracer_engine::axes_type_configs::*;
use serde_json::{json, Value};

pub fn cal_value(v: &Value) -> Option<CalValue> {
    match v {
        Value::Null => None,
        Value::String(s) => Some(CalValue::Str(s.clone())),
        Value::Object(o) => Some(CalValue::Num(num(&o["n"]))),
        other => panic!("bad slot {other}"),
    }
}

fn cal_value_out(v: &Option<CalValue>) -> Value {
    match v {
        None => Value::Null,
        Some(CalValue::Str(s)) => json!(s),
        Some(CalValue::Num(n)) => json!({ "n": enc(*n) }),
    }
}

pub fn calibration(input: &Value) -> Calibration {
    let mut cal = Calibration::new(Some(input["dims"].as_u64().unwrap() as usize));
    for p in input["points"].as_array().unwrap() {
        cal.add_point(num(&p[0]), num(&p[1]), cal_value(&p[2]), cal_value(&p[3]), cal_value(&p[4]));
    }
    cal
}

fn cal_out(cal: &Calibration) -> Value {
    Value::Array(
        (0..cal.get_count() as i64)
            .map(|i| {
                let p = cal.get_point(i).unwrap();
                json!([enc(p.px), enc(p.py), cal_value_out(&p.dx), cal_value_out(&p.dy), cal_value_out(&p.dz)])
            })
            .collect(),
    )
}

pub fn str_map(v: &Value) -> StrMap {
    v.as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string())).collect()).unwrap_or_default()
}

fn map_json(m: &StrMap) -> Value {
    Value::Object(m.iter().map(|(k, v)| (k.clone(), json!(v))).collect())
}

fn opt_str(v: Option<String>) -> Value {
    v.map_or(Value::Null, Value::String)
}

fn config(input: &Value) -> AxesTypeConfig {
    config_by_id(input["id"].as_str().unwrap()).expect("known id")
}

fn summarize(c: &AxesTypeConfig, axes: &AnyAxes) -> Value {
    let a = axes.as_axes();
    let probes = [(0.0, 0.0), (120.0, 380.0), (333.5, 210.25), (480.0, 60.0), (-40.0, 700.0)];
    json!({
        "name": a.name(),
        "labels": a.value_names(),
        "meta": Value::Object(a.get_metadata()),
        "readings": probes.iter().map(|&(x, y)| Value::Array(axes.pixel_to_data(x, y).into_iter().map(enc).collect())).collect::<Vec<_>>(),
        "options": c.extract_options(axes).map_or(Value::Null, |m| map_json(&m)),
        "globals": c.extract_global_values(axes).map_or(Value::Null, |m| map_json(&m)),
        "slots": c.slots_from_axes(axes).map_or(Value::Null, |s| json!(s)),
    })
}

fn view(v: &Value) -> Option<DataPointView> {
    if v.is_null() {
        return None;
    }
    let data = v["data"].as_array().map(|a| a.iter().map(num).collect());
    Some(DataPointView { px: num(&v["px"]), py: num(&v["py"]), data })
}

fn opt_num(v: Option<f64>) -> Value {
    v.map_or(Value::Null, enc)
}

fn run(c: &Case, clock: &Clock) -> Option<Value> {
    let i = &c.input;
    Some(match c.fn_name.as_str() {
        "config" => {
            let mut o = config(i).to_json();
            // the Map type holds lines and areas too since 3.3, and is called Area
            if o["id"] == "map" {
                assert_eq!(o["label"], "Area");
                o["label"] = json!("Map");
            }
            // boxes and candles are read from the picture since 3.5; before, both said why they were not
            let refused = match o["id"].as_str() {
                Some("boxplot") => Some("Auto-extract can\u{2019}t find a box\u{2019}s five values from its color - place its Whisker Lo/Q1/Median/Q3/Whisker Hi points by hand."),
                Some("candlestick") => Some("Auto-extract can\u{2019}t find a candle\u{2019}s four values on its own - mark each candle by hand instead, and the walk will name each click as you go."),
                _ => None,
            };
            if let Some(why) = refused {
                assert_eq!(o["autoExtractKind"], "boxes");
                o["autoExtractKind"] = json!("none");
                o["autoExtractRefusal"] = json!(why);
            }
            without_breaks(&mut o);
            o
        }
        "defaultOptionValues" => {
            let mut o = map_json(&default_option_values(&config(i)));
            without_breaks(&mut o);
            o
        }
        "commonOriginPairs" => Value::Array(
            common_origin_pairs(&config(i))
                .iter()
                .map(|p| {
                    let mut o = json!({"from": p.from, "to": p.to});
                    if let Some(pre) = &p.prefill {
                        o["prefill"] = json!(pre);
                    }
                    o
                })
                .collect(),
        ),
        "mustDiffer" => json!(must_differ(&config(i), i["a"].as_str().unwrap(), i["b"].as_str().unwrap())),
        "calibrationCompatible" => {
            json!(calibration_compatible(&config_by_id(i["a"].as_str().unwrap())?, &config_by_id(i["b"].as_str().unwrap())?))
        }
        "optionBool" => json!(option_bool(&str_map(&i["options"]), i["key"].as_str().unwrap())),
        "commonOriginReuse" => {
            let placed: Vec<String> = i["placed"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
            let to_step = i["fields"].as_u64().map(|n| CalibStepInfo {
                key: "t".into(),
                label: "T".into(),
                color: String::new(),
                prompt: String::new(),
                value_fields: (0..n)
                    .map(|k| CalibValueField {
                        key: format!("f{k}"),
                        label: "L".into(),
                        field: ValueSlot::Dx,
                        optional: false,
                        default_value: None,
                        blank_value: None,
                    })
                    .collect(),
                label_below: false,
                reused_prompt: None,
            });
            match common_origin_reuse(&config(i), i["enabled"].as_bool().unwrap(), i["next"].as_str(), &|k| placed.iter().any(|p| p == k), to_step.as_ref()) {
                None => Value::Null,
                Some((from, prefill)) => json!({"from": from, "prefill": prefill}),
            }
        }
        "stepsForOptions" => {
            let cfg = config(i);
            Value::Array(cfg.steps_for_options(&cfg.fixed_steps, &str_map(&i["options"]))?.iter().map(step_json).collect())
        }
        "checkGuards" => {
            let steps: Vec<CalibStepInfo> = i["steps"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| CalibStepInfo {
                    key: s[0].as_str().unwrap().into(),
                    label: s[1].as_str().unwrap().into(),
                    color: String::new(),
                    prompt: String::new(),
                    value_fields: Vec::new(),
                    label_below: false,
                    reused_prompt: None,
                })
                .collect();
            opt_str(check_guards(&config(i), &calibration(i), &str_map(&i["options"]), &str_map(&i["globals"]), &steps, clock))
        }
        "checkValues" => {
            let cfg = config(i);
            assert!(cfg.has_check_values());
            opt_str(cfg.check_values(&calibration(i), &str_map(&i["options"]), &str_map(&i["globals"]), clock))
        }
        "buildAxes" => {
            let cfg = config(i);
            let mut cal = calibration(i);
            let (options, globals) = (str_map(&i["options"]), str_map(&i["globals"]));
            let ctx = BuildAxesContext { global_values: &globals, options: &options, image_height: num(&i["imageHeight"]), clock };
            match cfg.build_axes(&mut cal, &ctx) {
                Err(e) => json!({"error": e, "cal": cal_out(&cal)}),
                Ok(axes) => json!({"axes": summarize(&cfg, &axes), "cal": cal_out(&cal)}),
            }
        }
        "derived" => {
            let cfg = config(i);
            let axes_cfg = config_by_id(i["axesFrom"].as_str().unwrap())?;
            let mut cal = calibration(i);
            let (options, globals) = (str_map(&i["options"]), str_map(&i["globals"]));
            let ctx = BuildAxesContext { global_values: &globals, options: &options, image_height: 0.0, clock };
            let axes = axes_cfg.build_axes(&mut cal, &ctx).ok()?;
            Value::Array(
                i["tuples"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|t| {
                        let tuple: Vec<Option<DataPointView>> = t["tuple"].as_array().unwrap().iter().map(view).collect();
                        let tctx = TupleContext {
                            apex: if t["apex"].is_null() { None } else { Some((num(&t["apex"]["x"]), num(&t["apex"]["y"]))) },
                            stack_base: if t["stackBase"].is_null() { None } else { Some(num(&t["stackBase"])) },
                        };
                        let mut o = json!({"compute": opt_num(cfg.derived_compute(&tuple, &axes, &tctx))});
                        if let Some(iv) = cfg.derived_interval(&tuple, &axes) {
                            o["interval"] = iv.map_or(Value::Null, |(lo, hi)| json!({"min": enc(lo), "max": enc(hi)}));
                        }
                        if let Some(a) = cfg.derived_advisory(&tuple, &axes) {
                            o["advisory"] = a.map_or(Value::Null, |a| json!(a.as_str()));
                        }
                        if let Some(n) = cfg.derived_names_for(&axes) {
                            o["namesFor"] = json!(n);
                        }
                        let cells = |c: Vec<Option<f64>>| Value::Array(c.into_iter().map(opt_num).collect());
                        if let Some(cs) = cfg.derived_cells_for(&tuple, &axes, Some(&tctx)) {
                            o["cellsFor"] = cells(cs);
                            o["cellsForNoCtx"] = cells(cfg.derived_cells_for(&tuple, &axes, None).unwrap());
                        }
                        o
                    })
                    .collect(),
            )
        }
        _ => return None,
    })
}

#[test]
fn axes_type_configs_match_the_typescript() {
    let zone = Utc;
    let now = 1709640000000.0; // Date.UTC(2024, 2, 5, 12), the generator's frozen clock
    let clock = Clock::new(now, &zone);
    replay("engine_axes_type_configs", 0.0, |c| run(c, &clock));
}
