//! Replays rust/golden/data/engine_calibration_session.json: scripts of public-method calls on a session, each step
//! compared on what the call returned and on what changed in the session's observation (its undo snapshot, which
//! carries every dataset through the project model's serializer, and the walk's and the table's getters).
//! Exact (tolerance 0): the session only routes values through the core crate, which is bit-exact.

mod common;

use common::{diff, enc, load, num};
use plottracer_core::model::category_axis::{CategoryAxisPoint, TickConvention};
use plottracer_core::model::date_conversion::{Clock, Utc};
use plottracer_core::model::plot_data::PlotData;
use plottracer_core::model::plot_data_layers::read_heatmap_layer;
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

/// A number argument as JavaScript would use it: null and non-numbers read as NaN (every caller only tests it).
fn numish(v: &Value) -> f64 {
    match v {
        Value::Number(_) => num(v),
        Value::String(x) if x == "NaN" || x == "Infinity" || x == "-Infinity" => num(v),
        _ => f64::NAN,
    }
}

fn roles_json(roles: &[Option<plottracer_engine::calibration_session::PointRole>]) -> Value {
    Value::Array(roles.iter().map(|r| r.map_or(Value::Null, |r| json!(r.as_str()))).collect())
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

/// A list as one entry per item plus its length, as the generator flattens it.
fn per_item(out: &mut Map<String, Value>, key: &str, items: Value) {
    let items = match items {
        Value::Array(a) => a,
        _ => Vec::new(),
    };
    out.insert(format!("{key}.length"), json!(items.len()));
    for (j, x) in items.into_iter().enumerate() {
        out.insert(format!("{key}.{j}"), x);
    }
}

/// The generator's observation, flattened as it flattens it.
fn observe(session: &CalibrationSession) -> Map<String, Value> {
    let mut out = Map::new();
    if let Value::Object(state) = session.capture_state().to_json() {
        for (k, v) in state {
            match (k.as_str(), v) {
                ("plotData", Value::Object(pd)) => {
                    for (k3, v3) in pd {
                        match (k3.as_str(), v3) {
                            ("datasetColl", Value::Array(ds)) => {
                                out.insert("state.plotData.datasetColl.length".into(), json!(ds.len()));
                                for (i, mut d) in ds.into_iter().enumerate() {
                                    let data = d.as_object_mut().and_then(|o| o.remove("data")).unwrap_or(json!([]));
                                    out.insert(format!("state.plotData.datasetColl.{i}"), d);
                                    per_item(&mut out, &format!("state.plotData.datasetColl.{i}.data"), data);
                                }
                            }
                            (_, v3) => {
                                out.insert(format!("state.plotData.{k3}"), v3);
                            }
                        }
                    }
                }
                (_, v) => {
                    out.insert(format!("state.{k}"), v);
                }
            }
        }
    }
    out.insert("si".into(), json!(session.get_step_index()));
    out.insert("cur".into(), session.get_current_step().map_or(Value::Null, |s| json!(s.key)));
    out.insert("cal".into(), json!(session.is_calibrated()));
    out.insert("chosen".into(), json!(session.is_step_chosen()));
    out.insert("last".into(), json!(session.shows_last_calibration()));
    out.insert("reuse".into(), Value::Array(session.get_reusable_steps().iter().map(|s| json!(s.key)).collect()));
    out.insert("infos".into(), infos_json(session));
    out.insert("slot".into(), json!(session.get_current_slot_label()));
    out.insert("stage".into(), json!(session.get_exploded_stage().as_str()));
    out.insert("incomplete".into(), json!(session.category_axis_incomplete()));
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
        let n = |i: usize| a.get(i).map_or(f64::NAN, numish);
        let i = |i: usize| a.get(i).map_or(-1, |v| numish(v) as i64);
        // an optional trailing index argument: absent (or undefined) is None
        let oi = |i: usize| a.get(i).filter(|v| !v.is_null() && v.as_str() != Some(UNDEF)).map(|v| numish(v) as i64);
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
            // a step by its key, as the generator records it (its contents are the config's)
            "getCurrentStep" => se.get_current_step().as_ref().map_or(Value::Null, |st| json!(st.key)),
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
            "getReusableSteps" => Value::Array(se.get_reusable_steps().iter().map(|st| json!(st.key)).collect()),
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
            // the observation's own `infos`, which the step's delta already compares
            "getDatasetInfos" => json!("__infos__"),
            "getDataPoints" => points_json(se),
            "reset" => {
                se.reset();
                undef()
            }
            "captureState" => {
                // the snapshot is the observation's own `state`, which the step's delta already compares
                self.snaps.insert(at, se.capture_state());
                json!("__state__")
            }
            "restoreState" => {
                let k = arg(0)["__snap__"].as_u64().unwrap() as usize;
                let snap = self.snaps.get(&k).cloned().expect("a recorded snapshot");
                // the generator restores a CLONE, so the snapshot itself is what the JSON says it is
                let snap = SessionSnapshot::from_json(&snap.to_json());
                self.session.restore_state(&snap);
                undef()
            }
            "addDataPoint" => match se.add_data_point(n(0), n(1)) {
                Ok(r) => json!(r.as_str()),
                Err(e) => json!({ "__throws__": e.to_string() }),
            },
            "addSegmentFillPoints" => {
                let pts: Vec<(f64, f64)> = arg(0).as_array().map(|v| v.iter().map(|p| (numish(&p["x"]), numish(&p["y"]))).collect()).unwrap_or_default();
                json!(se.add_segment_fill_points(&pts))
            }
            "addAnchorPoint" => json!(se.add_anchor_point(n(0), n(1)).as_str()),
            "getDataPointRoles" => roles_json(&se.get_data_point_roles()),
            "getDataPointRolesFor" => roles_json(&se.get_data_point_roles_for(i(0))),
            "getTupleLabel" => json!(se.get_tuple_label(i(0), oi(1).map(|x| x as usize))),
            "setTupleLabel" => json!(se.set_tuple_label(i(0), &s(&arg(1)))),
            "getPointLabels" => json!(se.get_point_labels(i(0))),
            "setPointLabel" => {
                se.set_point_label(i(0), &s(&arg(1)));
                undef()
            }
            "categoryAxisIncomplete" => json!(se.category_axis_incomplete()),
            "categoryIndexOfBand" => json!(se.category_index_of_band(i(0), arg(1).as_bool().unwrap_or(false))),
            "categoryBandAt" => json!(se.category_band_at(n(0), n(1))),
            "getMetadataKeys" => json!(se.get_metadata_keys()),
            "hasSlots" => json!(se.has_slots()),
            "getSlotNames" => json!(se.get_slot_names(oi(0).map(|x| x as usize))),
            "getErrorSlotNames" => json!(se.get_error_slot_names(oi(0).map(|x| x as usize))),
            "setSlotNames" => json!(se.set_slot_names(strs(&arg(0)))),
            "applyBoxPlotGroups" => json!(se.apply_box_plot_groups()),
            "getCurrentSlotIndex" => json!(se.get_current_slot_index()),
            "getCurrentTupleIndex" => json!(se.get_current_tuple_index()),
            "firstPixelOfTuple" => json!(se.first_pixel_of_tuple(i(0), oi(1))),
            "pixelsOfTuple" => json!(se.pixels_of_tuple(i(0), oi(1))),
            "tupleIndexOfPixel" => json!(se.tuple_index_of_pixel(oi(0), oi(1))),
            "setSlotCursor" => json!(se.set_slot_cursor(oi(0), i(1))),
            "getCurrentSlotLabel" => json!(se.get_current_slot_label()),
            "setNextSectorExploded" => {
                se.set_next_sector_exploded(arg(0).as_bool().unwrap_or(false));
                undef()
            }
            "isAwaitingExplodedApex" => json!(se.is_awaiting_exploded_apex()),
            "getExplodedStage" => json!(se.get_exploded_stage().as_str()),
            "cancelExplodedSector" => {
                se.cancel_exploded_sector();
                undef()
            }
            "getExplodedEdgesPlaced" => json!(se.get_exploded_edges_placed()),
            "getSectorApex" => se.get_sector_apex(i(0), oi(1).map(|x| x as usize)).map_or(Value::Null, |(x, y)| json!({"x": enc(x), "y": enc(y)})),
            "nextSlot" => {
                se.next_slot();
                undef()
            }
            "previousSlot" => {
                se.previous_slot();
                undef()
            }
            "ringClosingPixel" => json!(se.ring_closing_pixel(n(0), n(1))),
            "getSpokeIndexOfPoint" => json!(se.get_spoke_index_of_point(i(0))),
            "previewSpiderCapture" => se
                .preview_spider_capture(n(0), n(1))
                .map_or(Value::Null, |p| json!({"capturedOnLabel": p.captured_on_label, "nearestLabel": p.nearest_label, "offRayPx": enc(p.off_ray_px)})),
            "removeLastPoint" => {
                se.remove_last_point();
                undef()
            }
            "removeDataPointAt" => {
                se.remove_data_point_at(i(0));
                undef()
            }
            "removeDataPoints" => {
                let xs: Vec<i64> = arg(0).as_array().map(|v| v.iter().map(|x| numish(x) as i64).collect()).unwrap_or_default();
                se.remove_data_points(&xs);
                undef()
            }
            "activeHasErrorSeries" => json!(se.active_has_error_series()),
            "removeTuple" => {
                se.remove_tuple(i(0));
                undef()
            }
            "canSortByNearestNeighbour" => json!(se.can_sort_by_nearest_neighbour()),
            "sortByNearestNeighbour" => {
                se.sort_by_nearest_neighbour();
                undef()
            }
            "errorCapDragLine" => match usize::try_from(i(0)) {
                Ok(d) => se.error_cap_drag_line(d, i(1)).map_or(Value::Null, |l| {
                    json!({"origin": {"x": enc(l.origin.0), "y": enc(l.origin.1)}, "direction": {"x": enc(l.direction.0), "y": enc(l.direction.1)}})
                }),
                Err(_) => Value::Null,
            },
            "updateDataPointPixel" => {
                se.update_data_point_pixel(i(0), n(1), n(2));
                undef()
            }
            "setDataPointValue" => json!(se.set_data_point_value(i(0), i(1), n(2))),
            "getSuppliedDimsFor" => json!(se.get_supplied_dims_for(i(0))),
            "setStackedHeight" => match usize::try_from(i(0)) {
                Ok(d) => json!(se.set_stacked_height(d, i(1), n(2))),
                Err(_) => json!(false),
            },
            "clearPoints" => {
                se.clear_points();
                undef()
            }
            "loadCalibrated" => {
                let doc = arg(0);
                let mut pd = PlotData::new();
                pd.deserialize(&doc["__plotData__"], &Clock::new(1709640000000.0, &Utc));
                let axes = pd.get_axes_coll().first().map(|(_, a)| a.clone()).expect("a document with axes");
                let datasets = pd.get_datasets().iter().map(|(_, d)| d.clone()).collect();
                let cat = if doc["cat"] == true { pd.get_category_axis_coll().first().map(|(_, c)| c.clone()) } else { None };
                let regions: Vec<NotDataRegion> = arg(2).as_array().map(|v| v.iter().map(region_from).collect()).unwrap_or_default();
                let area = if arg(3).is_object() { Some(area_from(&arg(3))) } else { None };
                let layer = if arg(1).is_null() { None } else { read_heatmap_layer(Some(&arg(1))) };
                se.load_calibrated(axes, datasets, cat, layer, &regions, area);
                undef()
            }
            "transformAllPixels" => {
                let m: Vec<f64> = arg(0)["__affine__"].as_array().unwrap().iter().map(num).collect();
                se.transform_all_pixels(|x, y| (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]));
                undef()
            }
            _ => return None,
        })
    }
}

#[test]
fn the_tests_scripts_match_the_typescript() {
    replay_scripts("engine_calibration_session");
}

#[test]
fn the_tests_scripts_on_the_other_types_match_the_typescript() {
    replay_scripts("engine_calibration_session_tail");
}

#[test]
fn seeded_walks_match_the_typescript() {
    replay_scripts("engine_calibration_session_seeded");
}

fn replay_scripts(name: &str) {
    let cases = load(name);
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
            // a key the TypeScript saw change only in its members' ORDER (a JSON object's insertion order, which a
            // serde map does not keep) is compared on its value
            if let Some(exp) = expected["obs"].as_object() {
                for k in exp.keys() {
                    if !delta.contains_key(k) {
                        if let Some(v) = now.get(k) {
                            delta.insert(k.clone(), v.clone());
                        }
                    }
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
