//! Replays rust/golden/data/engine_calibration_session.json: scripts of public-method calls on a session, each step
//! compared on what the call returned and on what changed in the session's observation (its undo snapshot, which
//! carries every dataset through the project model's serializer, and the walk's and the table's getters).
//! Exact (tolerance 0): the session only routes values through the core crate, which is bit-exact.

mod common;

use common::{diff, enc, load, num};
use plottracer_core::model::category_axis::{CategoryAxisPoint, TickConvention};
use plottracer_core::model::date_conversion::Utc;
use plottracer_core::model::plot_data_format::NotDataRegion;
use plottracer_engine::axes_type_configs::{config_by_id, step_json, StrMap};
use plottracer_engine::calibration_session::{CalibrationInputs, CalibrationSession, Placed, SessionSnapshot};
use plottracer_engine::data_area::{Corner, DataArea};
use serde_json::{json, Map, Value};
use std::collections::HashMap;

const UNDEF: &str = "__undefined__";

fn undef() -> Value {
    Value::String(UNDEF.into())
}

fn s(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn strs(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().map(|x| x.as_str().map(str::to_string).unwrap_or_else(|| x.to_string())).collect()).unwrap_or_default()
}

fn opt_str(o: Option<&str>) -> Value {
    o.map_or(Value::Null, |x| Value::String(x.into()))
}

fn str_map(m: &StrMap) -> Value {
    Value::Object(m.iter().map(|(k, v)| (k.clone(), Value::String(v.clone()))).collect())
}

fn str_map_from(v: &Value) -> StrMap {
    v.as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), s(v))).collect()).unwrap_or_default()
}

fn area_json(a: Option<DataArea>) -> Value {
    a.map_or(Value::Null, |a| json!({"x": enc(a.x), "y": enc(a.y), "width": enc(a.width), "height": enc(a.height)}))
}

fn area_from(v: &Value) -> DataArea {
    let f = |k: &str| match &v[k] {
        Value::Number(n) => n.as_f64().unwrap(),
        _ => f64::NAN,
    };
    DataArea { x: f("x"), y: f("y"), width: f("width"), height: f("height") }
}

fn region_json(r: &NotDataRegion) -> Value {
    let mut o = json!({"x": enc(r.x), "y": enc(r.y), "width": enc(r.width), "height": enc(r.height)});
    if r.legend {
        o["kind"] = json!("legend");
    }
    o
}

fn region_from(v: &Value) -> NotDataRegion {
    let a = area_from(v);
    NotDataRegion { x: a.x, y: a.y, width: a.width, height: a.height, legend: v["kind"] == "legend" }
}

fn points_json(session: &CalibrationSession) -> Value {
    Value::Array(
        session
            .get_data_points()
            .iter()
            .map(|p| json!({"px": enc(p.px), "py": enc(p.py), "data": p.data.as_ref().map_or(Value::Null, |d| Value::Array(d.iter().map(|x| enc(*x)).collect()))}))
            .collect(),
    )
}

fn infos_json(session: &CalibrationSession) -> Value {
    Value::Array(
        session
            .get_dataset_infos()
            .iter()
            .map(|i| json!({"index": i.index, "name": i.name, "color": i.color.iter().map(|c| enc(*c)).collect::<Vec<_>>(), "pointCount": i.point_count, "active": i.active}))
            .collect(),
    )
}

/// The generator's observation, flattened one level as it flattens it.
fn observe(session: &CalibrationSession) -> Map<String, Value> {
    let mut out = Map::new();
    if let Value::Object(state) = session.capture_state().to_json() {
        for (k, v) in state {
            out.insert(format!("state.{k}"), v);
        }
    }
    out.insert("si".into(), json!(session.get_step_index()));
    out.insert("cur".into(), session.get_current_step().map_or(Value::Null, |s| json!(s.key)));
    out.insert("cal".into(), json!(session.is_calibrated()));
    out.insert("chosen".into(), json!(session.is_step_chosen()));
    out.insert("last".into(), json!(session.shows_last_calibration()));
    out.insert("reuse".into(), Value::Array(session.get_reusable_steps().iter().map(|s| json!(s.key)).collect()));
    out.insert("pts".into(), points_json(session));
    out.insert("infos".into(), infos_json(session));
    out
}

struct Run {
    session: CalibrationSession,
    snaps: HashMap<usize, SessionSnapshot>,
}

impl Run {
    /// One call; None for a method the replay does not know.
    fn call(&mut self, at: usize, name: &str, a: &[Value]) -> Option<Value> {
        let se = &mut self.session;
        let arg = |i: usize| a.get(i).cloned().unwrap_or(Value::Null);
        let n = |i: usize| a.get(i).map_or(f64::NAN, num);
        let i = |i: usize| a.get(i).map_or(-1, |v| num(v) as i64);
        Some(match name {
            "getSteps" => Value::Array(se.get_steps().iter().map(step_json).collect()),
            "getRepeatCount" => json!(se.get_repeat_count()),
            "addRepeat" => json!(se.add_repeat()),
            "removeRepeat" => json!(se.remove_repeat()),
            "getOptions" => str_map(se.get_options()),
            "setOption" => {
                se.set_option(&s(&arg(0)), &s(&arg(1)));
                undef()
            }
            "setImageHeight" => {
                se.set_image_height(n(0));
                undef()
            }
            "getCalibrationInputs" => {
                let c = se.get_calibration_inputs();
                json!({"placed": c.placed.to_json(), "optionValues": str_map(&c.option_values), "globalValues": str_map(&c.global_values)})
            }
            "adoptCalibration" => {
                let v = arg(0);
                let inputs = CalibrationInputs {
                    placed: Placed::from_json(&v["placed"]),
                    option_values: str_map_from(&v["optionValues"]),
                    global_values: str_map_from(&v["globalValues"]),
                };
                json!(se.adopt_calibration(&inputs))
            }
            "showsLastCalibration" => json!(se.shows_last_calibration()),
            "isCalibrated" => json!(se.is_calibrated()),
            "getCurrentStep" => se.get_current_step().as_ref().map_or(Value::Null, step_json),
            "getStepIndex" => json!(se.get_step_index()),
            "getPlacedPoints" => se.get_placed_points().to_json(),
            "getPendingPixel" => se.get_pending_pixel().map_or(Value::Null, |(x, y)| json!({"px": enc(x), "py": enc(y)})),
            "getCalibrationError" => opt_str(se.get_calibration_error()),
            "getGlobalFieldValues" => str_map(se.get_global_field_values()),
            "setGlobalFieldValue" => {
                se.set_global_field_value(&s(&arg(0)), &s(&arg(1)));
                undef()
            }
            "handleCalibrationClick" => json!(se.handle_calibration_click(n(0), n(1)).as_str()),
            "isStepChosen" => json!(se.is_step_chosen()),
            "chooseStep" => json!(se.choose_step(&s(&arg(0)))),
            "getReusableSteps" => Value::Array(se.get_reusable_steps().iter().map(step_json).collect()),
            "reuseStepPixel" => json!(se.reuse_step_pixel(&s(&arg(0)), arg(1).as_bool().unwrap_or(false))),
            "withdrawReusedPixels" => json!(se.withdraw_reused_pixels()),
            "confirmCalibrationValues" => json!(se.confirm_calibration_values(&strs(&arg(0)))),
            "runCalibration" => json!(se.run_calibration()),
            "setSpokeName" => json!(se.set_spoke_name(i(0) as usize, &s(&arg(1)))),
            "setCalibrationValues" => json!(se.set_calibration_values(&s(&arg(0)), &strs(&arg(1)))),
            "updateCalibPointPixel" => {
                se.update_calib_point_pixel(&s(&arg(0)), n(1), n(2));
                undef()
            }
            "supportsCategoryTicks" => json!(se.supports_category_ticks()),
            "setCategoryCount" => json!(se.set_category_count(n(0))),
            "markCategories" => json!(se.mark_categories()),
            "setCategoryTickConvention" => match TickConvention::parse(&s(&arg(0))) {
                Some(c) => json!(se.set_category_tick_convention(c)),
                None => json!(false),
            },
            "moveCategoryTick" => {
                let p = arg(1);
                json!(se.move_category_tick(n(0), CategoryAxisPoint { x: num(&p["x"]), y: num(&p["y"]) }))
            }
            "applyDetectedCategoryTicks" => {
                let ps: Vec<f64> = arg(0).as_array().map(|v| v.iter().map(num).collect()).unwrap_or_default();
                json!(se.apply_detected_category_ticks(&ps))
            }
            "getNotDataRegions" => Value::Array(se.get_not_data_regions().iter().map(region_json).collect()),
            "setNotDataRegions" => {
                let rs: Vec<NotDataRegion> = arg(0).as_array().map(|v| v.iter().map(region_from).collect()).unwrap_or_default();
                se.set_not_data_regions(&rs);
                undef()
            }
            "getLegendRegion" => area_json(se.get_legend_region()),
            "setLegendRegion" => {
                se.set_legend_region(area_from(&arg(0)));
                undef()
            }
            "moveNotDataRegionCorner" => match Corner::parse(&s(&arg(1))) {
                Some(c) if i(0) >= 0 => json!(se.move_not_data_region_corner(i(0) as usize, c, n(2), n(3))),
                _ => json!(false),
            },
            "getDataArea" => area_json(se.get_data_area()),
            "setDataArea" => json!(se.set_data_area(area_from(&arg(0)))),
            "moveDataAreaCorner" => match Corner::parse(&s(&arg(0))) {
                Some(c) => json!(se.move_data_area_corner(c, n(1), n(2))),
                None => json!(false),
            },
            "seriesWithReadings" => json!(se.series_with_readings()),
            "setActiveDataset" => {
                se.set_active_dataset(i(0));
                undef()
            }
            "addDataset" => {
                let name = a.first().and_then(Value::as_str).filter(|x| *x != UNDEF);
                json!(se.add_dataset(name))
            }
            "datasetNameError" => opt_str(se.dataset_name_error(i(0) as usize, &s(&arg(1))).as_deref()),
            "removeDataset" => {
                se.remove_dataset(i(0));
                undef()
            }
            "renameDataset" => {
                if i(0) < 0 {
                    Value::Null
                } else {
                    opt_str(se.rename_dataset(i(0) as usize, &s(&arg(1))).as_deref())
                }
            }
            "giveBackName" => {
                if i(0) >= 0 {
                    se.give_back_name(i(0) as usize, arg(1)["relationsStay"].as_bool().unwrap_or(false));
                }
                undef()
            }
            "setDatasetColor" => {
                let c = arg(1);
                if i(0) >= 0 {
                    se.set_dataset_color(i(0) as usize, [num(&c[0]), num(&c[1]), num(&c[2])]);
                }
                undef()
            }
            "getDatasetCount" => json!(se.get_dataset_count()),
            "getActiveDatasetIndex" => json!(se.get_active_dataset_index()),
            "getDatasetInfos" => infos_json(se),
            "getDataPoints" => points_json(se),
            "reset" => {
                se.reset();
                undef()
            }
            "captureState" => {
                let snap = se.capture_state();
                let out = snap.to_json();
                self.snaps.insert(at, snap);
                out
            }
            "restoreState" => {
                let k = arg(0)["__snap__"].as_u64().unwrap() as usize;
                let snap = self.snaps.get(&k).cloned().expect("a recorded snapshot");
                // the generator restores a CLONE, so the snapshot itself is what the JSON says it is
                let snap = SessionSnapshot::from_json(&snap.to_json());
                self.session.restore_state(&snap);
                undef()
            }
            _ => return None,
        })
    }
}

#[test]
fn calibration_session_scripts_match_the_typescript() {
    let cases = load("engine_calibration_session");
    assert!(!cases.is_empty());
    let mut failures = Vec::new();
    let mut steps_total = 0;
    'cases: for (ci, c) in cases.iter().enumerate() {
        let ty = c.input["type"].as_str().unwrap();
        let config = config_by_id(ty).unwrap_or_else(|| panic!("no config {ty}"));
        let mut session = CalibrationSession::new(config);
        session.set_clock(Some(1709640000000.0), &Utc); // Date.UTC(2024, 2, 5, 12), the generator's frozen clock
        let mut run = Run { session, snaps: HashMap::new() };
        let mut prev: Map<String, Value> = Map::new();
        let ops = c.input["ops"].as_array().unwrap();
        let outs = c.output.as_array().unwrap();
        for (si, (op, expected)) in ops.iter().zip(outs).enumerate() {
            steps_total += 1;
            let op = op.as_array().unwrap();
            let name = op[0].as_str().unwrap();
            let Some(ret) = run.call(si, name, &op[1..]) else {
                failures.push(format!("case {ci} ({ty}) step {si}: {name} not handled"));
                continue 'cases;
            };
            if let Some(d) = diff(&expected["ret"], &ret, 0.0, "ret") {
                failures.push(format!("case {ci} ({ty}) step {si} {name}: {d}"));
                continue 'cases;
            }
            let now = observe(&run.session);
            let mut delta = Map::new();
            for (k, v) in &now {
                if prev.get(k) != Some(v) {
                    delta.insert(k.clone(), v.clone());
                }
            }
            for k in prev.keys() {
                if !now.contains_key(k) {
                    delta.insert(k.clone(), json!("__gone__"));
                }
            }
            if let Some(d) = diff(&expected["obs"], &Value::Object(delta), 0.0, "obs") {
                failures.push(format!("case {ci} ({ty}) step {si} {name} {}: {d}", Value::Array(op[1..].to_vec())));
                continue 'cases;
            }
            prev = now;
        }
    }
    if !failures.is_empty() {
        let n = failures.len();
        failures.truncate(12);
        panic!("{n} of {} scripts differ ({steps_total} steps):\n{}", cases.len(), failures.join("\n"));
    }
    eprintln!("{} scripts, {steps_total} steps", cases.len());
}
