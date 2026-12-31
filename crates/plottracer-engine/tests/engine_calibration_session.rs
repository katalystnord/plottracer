//! Replays golden/data/engine_calibration_session.json: scripts of public-method calls on a session, each step
//! compared on what the call returned and on what changed in the session's observation (its undo snapshot, which
//! carries every dataset through the project model's serializer, and the walk's and the table's getters).
//! Exact (tolerance 0): the session only routes values through the core crate, which is bit-exact.

mod common;

use common::{diff, enc, load, num, without_breaks};
use plottracer_core::model::category_axis::{CategoryAxisPoint, TickConvention};
use plottracer_core::model::date_conversion::{Clock, Utc};
use plottracer_core::model::plot_data::PlotData;
use plottracer_core::model::dataset::PixelMetadata;
use plottracer_core::model::plot_data_layers::read_heatmap_layer;
use plottracer_core::model::plot_data_format::NotDataRegion;
use plottracer_engine::axes_type_configs::{config_by_id, step_json, AutoExtractKind, StrMap};
use plottracer_core::algorithms::error_bar::{ErrorBarPoint, ErrorRole};
use plottracer_core::algorithms::error_bar_find::RasterImage;
use plottracer_core::model::export_precision::PrecisionMode;
use plottracer_engine::contour_level::ContourLevelSource;
use plottracer_engine::export_assembly::{build_export_json, ExportAssemblyInput, ExportScope};
use plottracer_engine::project_file::serialize_project;
use plottracer_engine::spreadsheet_model::build_spreadsheet_series;
use plottracer_engine::contour_label::LabelRead;
use plottracer_engine::line_edits::{LinePoint, LinePointRole};
use plottracer_engine::error_relation::ErrorRelation;
use plottracer_engine::calibration_session::{AbsentEnd, CalibrationInputs, CalibrationSession, Placed, SessionSnapshot};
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
    out.values_mut().for_each(without_breaks);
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
            "getDatasetCount" => json!(se.series_count()),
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
            "getMetadataKeys" => json!(se.point_metadata_keys()),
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
                se.drop_tuple(i(0));
                undef()
            }
            "canSortByNearestNeighbour" => json!(se.can_sort_by_nearest_neighbour()),
            "sortByNearestNeighbour" => {
                se.sort_by_nearest_neighbour();
                undef()
            }
            "errorCapDragLine" => match usize::try_from(i(0)) {
                Ok(d) => se.error_cap_drag_line(d, i(1)).map_or(Value::Null, |l| {
                    json!({"origin": {"x": enc(l.origin.x), "y": enc(l.origin.y)}, "direction": {"x": enc(l.direction.x), "y": enc(l.direction.y)}})
                }),
                Err(_) => Value::Null,
            },
            "nudgeSelection" => {
                let picked: Vec<(usize, i64)> = arg(0).as_array().unwrap().iter().map(|p| (p["index"].as_u64().unwrap() as usize, num(&p["point"]) as i64)).collect();
                se.nudge_selection(&picked, n(1), n(2));
                undef()
            }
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
                let axes = pd.axes_list().first().map(|(_, a)| a.clone()).expect("a document with axes");
                let datasets = pd.all_series().iter().map(|(_, d)| d.clone()).collect();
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
            "getDatumPixelIndices" => json!(se.get_datum_pixel_indices(i(0))),
            "getErrorColumns" => Value::Array(
                se.get_error_columns(i(0)).iter().map(|c| json!({"role": c.role.as_str(), "valueIndex": c.value_index, "label": c.label})).collect(),
            ),
            "getErrorRows" => rows_json(&se.get_error_rows(i(0), mode(&arg(1)))),
            "getErrorDeltaRows" => rows_json(&se.get_error_delta_rows(i(0), mode(&arg(1)))),
            "getErrorRowsByTuple" => sparse_rows_json(&se.get_error_rows_by_tuple(i(0), mode(&arg(1)))),
            "getErrorDeltaRowsByTuple" => sparse_rows_json(&se.get_error_delta_rows_by_tuple(i(0), mode(&arg(1)))),
            "getCapPixelRoles" => Value::Array(
                se.get_cap_pixel_roles(i(0))
                    .iter()
                    .map(|c| {
                        c.as_ref().map_or(Value::Null, |c| {
                            json!({"role": c.role.as_str(), "line": c.line.map_or(Value::Null, |l| json!({"origin": xy(l.origin.x, l.origin.y), "direction": xy(l.direction.x, l.direction.y)}))})
                        })
                    })
                    .collect(),
            ),
            "getContourLevel" => se.get_contour_level(i(0)).map_or(Value::Null, |l| json!({"value": enc(l.value), "source": l.source.as_str()})),
            "setContourLevelFromText" => opt_str(se.set_contour_level_from_text(i(0), &s(&arg(1))).as_deref()),
            "setContourLevel" => {
                let v = if arg(1).is_null() { None } else { Some(n(1)) };
                let src = ContourLevelSource::parse(&s(&arg(2))).unwrap_or(ContourLevelSource::Typed);
                opt_str(se.set_contour_level(i(0), v, src).as_deref())
            }
            "getErrorRelation" => se.get_error_relation(i(0)).map_or(Value::Null, |r| json!({"role": r.role.as_str(), "of": r.of})),
            "setErrorRelation" => {
                let r = arg(1);
                let rel = if r.is_null() { None } else { Some(ErrorRelation { role: ErrorRole::parse(&s(&r["role"])).unwrap(), of: s(&r["of"]) }) };
                opt_str(se.set_error_relation(i(0), rel.as_ref()).as_deref())
            }
            "getResolvedErrorBars" => Value::Array(se.get_resolved_error_bars(i(0)).iter().map(bar_json).collect()),
            "getErrorCapDeltas" => Value::Array(se.get_error_cap_deltas(i(0), mode(&arg(1))).iter().map(|v| v.map_or(Value::Null, enc)).collect()),
            "nearestDatumPixel" => {
                let p = arg(1);
                se.nearest_datum_pixel(i(0), (num(&p["x"]), num(&p["y"])), n(2)).map_or(Value::Null, |(k, pt)| {
                    let mut point = xy(pt.x, pt.y);
                    match &pt.metadata {
                        PixelMetadata::Map(m) => point["metadata"] = Value::Object(m.clone()),
                        PixelMetadata::Null => point["metadata"] = Value::Null,
                        PixelMetadata::Absent => point["metadata"] = undef(),
                    }
                    json!({"index": k, "point": point})
                })
            }
            "captureErrorCap" => {
                let o = arg(0);
                let d = (num(&o["datumPixel"]["x"]), num(&o["datumPixel"]["y"]));
                let c = (num(&o["capPixel"]["x"]), num(&o["capPixel"]["y"]));
                opt_str(se.capture_error_cap(numish(&o["targetIndex"]) as i64, d, c, &s(&o["baseName"])).as_deref())
            }
            "findErrorBars" => {
                let o = arg(0);
                let (data, w, h) = unrle(&o["image"]);
                let img = RasterImage { data: &data, width: w, height: h };
                let r = se.find_error_bars(numish(&o["targetIndex"]) as i64, &s(&o["baseName"]), &img);
                json!({"refusal": r.refusal, "found": r.found, "kept": r.kept, "absent": absent_json(&r.absent), "expected": r.expected})
            }
            "findErrorBarsEverySeries" => {
                let o = arg(0);
                let (data, w, h) = unrle(&o["image"]);
                let img = RasterImage { data: &data, width: w, height: h };
                let r = se.find_error_bars_every_series(&s(&o["baseName"]), &img);
                let series: Vec<Value> = r
                    .series
                    .iter()
                    .map(|x| json!({"index": x.index, "name": x.name, "found": x.found, "kept": x.kept, "absent": absent_json(&x.absent), "refusal": x.refusal}))
                    .collect();
                json!({"refusal": r.refusal, "series": series, "expected": r.expected})
            }
            "getErrorCarrierNames" => json!(se.get_error_carrier_names(oi(0).map(|x| x as usize))),
            "getValueColumns" => json!(se.get_value_columns(oi(0).map(|x| x as usize))),
            "getErrorWhiskers" => Value::Array(
                se.get_error_whiskers()
                    .iter()
                    .map(|w| {
                        let seg = |g: &plottracer_engine::histogram_glyph::GlyphSegment| json!({"from": xy(g.from.x, g.from.y), "to": xy(g.to.x, g.to.y)});
                        let mut o = json!({"bar": seg(&w.shape.bar), "cap": seg(&w.shape.cap), "color": w.color.iter().map(|c| enc(*c)).collect::<Vec<_>>()});
                        if let Some(id) = &w.cap_marker_id {
                            o["capMarkerId"] = json!(id);
                        }
                        o
                    })
                    .collect(),
            ),
            "removeErrorFromDatum" => json!(se.remove_error_from_datum(i(0), i(1))),
            "getTupleRows" => Value::Array(
                se.get_tuple_rows(oi(0).map(|x| x as usize))
                    .iter()
                    .map(|r| {
                        json!({
                            "tupleIndex": r.tuple_index, "label": r.label, "points": views_json(&r.points), "position": r.position,
                            "positionFrame": r.position_frame,
                            "positionSpan": r.position_span.map_or(Value::Null, |(a, b)| json!([enc(a), enc(b)])),
                            "positionHalfStep": r.position_half_step.map_or(Value::Null, enc),
                            "cells": opt_nums(&r.cells), "derived": r.derived.map_or(Value::Null, enc),
                            "interval": r.interval.map_or(Value::Null, |(a, b)| json!({"min": enc(a), "max": enc(b)})),
                        })
                    })
                    .collect(),
            ),
            "getSpiderTable" => {
                let t = se.get_spider_table();
                let cols: Vec<Value> = t
                    .columns
                    .iter()
                    .map(|c| {
                        json!({"seriesIndex": c.series_index, "seriesName": c.series_name, "profileIndex": c.profile_index, "label": c.label,
                            "values": opt_nums(&c.values), "pointIndices": c.point_indices, "supplied": c.supplied})
                    })
                    .collect();
                json!({"axisNames": t.axis_names, "axisRawNames": t.axis_raw_names, "columns": cols})
            }
            "getLayeredNotice" => opt_str(se.get_layered_notice()),
            "getBarCategoryTable" => {
                let t = se.get_bar_category_table();
                let mark = |m: &(usize, usize, usize)| json!({"seriesIndex": m.0, "categoryIndex": m.1, "tupleIndex": m.2});
                let cols: Vec<Value> = t
                    .columns
                    .iter()
                    .map(|c| {
                        json!({"seriesIndex": c.series_index, "seriesName": c.series_name, "valueColumns": c.value_columns,
                            "derivedColumnIndex": c.derived_column_index, "cells": c.cells.iter().map(|r| opt_nums(r)).collect::<Vec<_>>(),
                            "supplied": c.supplied, "tupleIndices": c.tuple_indices})
                    })
                    .collect();
                json!({
                    "categoryNames": t.category_names, "categoryRawNames": t.category_raw_names, "valueColumns": t.value_columns,
                    "derivedColumnIndex": t.derived_column_index, "columns": cols,
                    "crowded": t.crowded.iter().map(mark).collect::<Vec<_>>(),
                    "advisory": t.advisory.iter().map(|(m, k)| { let mut o = mark(m); o["kind"] = json!(k.as_str()); o }).collect::<Vec<_>>(),
                })
            }
            "valuePointIndexFor" => json!(se.value_point_index_for(i(0), i(1), oi(2).map(|x| x as usize))),
            "renameCategory" => json!(se.rename_category(n(0), &s(&arg(1)))),
            "getHistogramBins" => Value::Array(
                se.get_histogram_bins()
                    .iter()
                    .map(|b| {
                        b.as_ref().map_or(Value::Null, |b| {
                            let mut o = json!({"binStart": enc(b.bin_start), "binEnd": enc(b.bin_end), "value": enc(b.value)});
                            if let Some(e) = b.value_err {
                                o["valueErr"] = enc(e);
                            }
                            o
                        })
                    })
                    .collect(),
            ),
            "getBoxPlotGlyphs" => Value::Array(se.get_box_plot_glyphs().iter().map(|g| segs_json(g)).collect()),
            "getCandlestickGlyphs" => Value::Array(
                se.get_candlestick_glyphs()
                    .iter()
                    .map(|g| json!({"segments": segs_json(&g.segments), "body": g.body.iter().map(|p| xy(p.x, p.y)).collect::<Vec<_>>(), "coherent": g.coherent, "rising": g.rising}))
                    .collect(),
            ),
            "setCandleRising" => json!(se.set_candle_rising(i(0), arg(1).as_bool().unwrap_or(false))),
            "setCandlesFlipped" => json!(se.set_candles_flipped(arg(0).as_bool().unwrap_or(false))),
            "candlesFlipped" => json!(se.candles_flipped()),
            "getAllDatasetsData" => Value::Array(
                se.get_all_datasets_data()
                    .iter()
                    .map(|d| {
                        let pts: Vec<Value> = d
                            .points
                            .iter()
                            .map(|p| json!({"px": enc(p.px), "py": enc(p.py), "data": p.data.as_ref().map_or(Value::Null, |v| Value::Array(v.iter().map(|x| enc(*x)).collect()))}))
                            .collect();
                        json!({"index": d.index, "color": d.color.iter().map(|c| enc(*c)).collect::<Vec<_>>(), "active": d.active, "points": pts, "roles": roles_json(&d.roles)})
                    })
                    .collect(),
            ),
            "getExportFields" => json!(se.get_export_fields()),
            "getTableValueLabels" => json!(se.get_table_value_labels()),
            "getTableDateFormats" => json!(se.get_table_date_formats()),
            "recordsPoints" => json!(se.records_points()),
            "getExportShape" => json!(se.get_export_shape().as_str()),
            "getExportRows" => Value::Array(
                se.get_export_rows(i(0), mode(&arg(1)))
                    .iter()
                    .map(|r| {
                        let mut o = json!({"px": enc(r.px), "py": enc(r.py), "values": r.values.iter().map(export_value_json).collect::<Vec<_>>()});
                        if let Some(role) = r.role {
                            o["role"] = json!(role.as_str());
                        }
                        if let Some(sp) = &r.supplied {
                            o["supplied"] = json!(sp);
                        }
                        o
                    })
                    .collect(),
            ),
            "getCalibrationPreview" => {
                let p = se.get_calibration_preview(oi(0));
                let segs: Vec<Value> = p
                    .segments
                    .iter()
                    .map(|g| {
                        let mut o = json!({"from": xy(g.from.x, g.from.y), "to": xy(g.to.x, g.to.y), "color": g.color});
                        if let Some(e) = g.emphasis {
                            o["emphasis"] = json!(e);
                        }
                        o
                    })
                    .collect();
                let circles: Vec<Value> = p
                    .circles
                    .iter()
                    .map(|c| {
                        let mut o = json!({"cx": enc(c.cx), "cy": enc(c.cy), "r": enc(c.r), "color": c.color});
                        if let Some(m) = c.marker {
                            o["marker"] = json!(m);
                        }
                        o
                    })
                    .collect();
                json!({"segments": segs, "circles": circles})
            }
            "addFoundLines" => {
                let lines: Vec<Vec<LinePoint>> = arg(0).as_array().map(|ls| ls.iter().map(line_from).collect()).unwrap_or_default();
                json!(se.add_found_lines(&lines))
            }
            "getLinePoints" => se.get_line_points(i(0)).map_or(Value::Null, |pts| Value::Array(pts.iter().map(line_point_json).collect())),
            "isGuidePointLine" => json!(se.is_guide_point_line(i(0))),
            "foundLineId" => se.found_line_id(i(0)).map_or(Value::Null, enc),
            "seriesNamesForLine" => json!(se.series_names_for_line(n(0))),
            "closeLine" => {
                se.close_line(i(0));
                undef()
            }
            "cutLineAt" => opt_str(se.cut_line_at(i(0), i(1)).as_deref()),
            "joinLines" => opt_str(se.join_lines(i(0), i(1)).as_deref()),
            "movePointsToLine" => {
                let ks: Vec<i64> = arg(1).as_array().map(|v| v.iter().map(|x| numish(x) as i64).collect()).unwrap_or_default();
                json!(se.move_points_to_line(i(0), &ks, i(2)))
            }
            "eraseLinesInRect" => json!(se.erase_lines_in_rect(area_from(&arg(0)))),
            "eraseInRect" => json!(se.erase_in_rect(area_from(&arg(0)))),
            "removeLinePoints" => match se.remove_line_points(&selection_from(&arg(0))) {
                Ok(n) => json!(n),
                Err(e) => json!({ "__throws__": e.to_string() }),
            },
            "lineNearest" => json!(se.line_nearest(n(0), n(1), n(2))),
            "moveSelectionToLine" => match se.move_selection_to_line(&selection_from(&arg(0)), i(1)) {
                Ok(n) => json!(n),
                Err(e) => json!({ "__throws__": e.to_string() }),
            },
            "replaceableFoundLines" => json!(se.replaceable_found_lines()),
            "getLabelRead" => se.get_label_read(i(0)).map_or(Value::Null, |l| {
                json!({"text": l.text, "value": l.value.map_or(Value::Null, enc), "refused": l.refused, "at": [enc(l.at[0]), enc(l.at[1])]})
            }),
            "setLabelRead" => {
                let v = arg(1);
                let read = if v.is_null() {
                    None
                } else {
                    Some(LabelRead {
                        text: s(&v["text"]),
                        value: v["value"].as_f64(),
                        refused: v["refused"].as_str().map(str::to_string),
                        at: [num(&v["at"][0]), num(&v["at"][1])],
                    })
                };
                se.set_label_read(i(0), read.as_ref());
                undef()
            }
            "addSpiderTracePoints" => {
                let pts: Vec<Option<(f64, f64)>> =
                    arg(0).as_array().map(|v| v.iter().map(|p| if p.is_null() { None } else { Some((num(&p["x"]), num(&p["y"]))) }).collect()).unwrap_or_default();
                json!(se.add_spider_trace_points(&pts))
            }
            "addBarDetectBoxes" => {
                let bx: Vec<((f64, f64), (f64, f64))> = arg(0)
                    .as_array()
                    .map(|v| v.iter().map(|b| ((num(&b["start"]["x"]), num(&b["start"]["y"])), (num(&b["end"]["x"]), num(&b["end"]["y"])))).collect())
                    .unwrap_or_default();
                json!(se.add_bar_detect_boxes(&bx))
            }
            "detectCategoryTicks" => {
                let (data, w, h) = unrle(&arg(0));
                let src = plottracer_core::algorithms::sample_pixel::PixelSource { data: &data, width: w, height: h };
                se.detect_category_ticks(&src).map_or(Value::Null, |d| {
                    json!({"positions": d.positions.iter().map(|x| enc(*x)).collect::<Vec<_>>(), "evenness": d.evenness.map_or(Value::Null, enc),
                        "pitch": d.pitch.map_or(Value::Null, enc), "expected": d.expected, "fits": d.fits})
                })
            }
            "categoryDividersForDetect" => se.category_dividers_for_detect().map_or(Value::Null, |d| {
                json!({"dividers": d.dividers.iter().map(|x| enc(*x)).collect::<Vec<_>>(), "categoryAxis": d.category_axis.to_string(), "reversed": d.reversed})
            }),
            "baselinePixelForDetect" => se.baseline_pixel_for_detect().map_or(Value::Null, |l| json!({"atPixel": enc(l.at_pixel), "tolerancePx": enc(l.tolerance_px)})),
            "severingRulePixelForDetect" => se.severing_rule_pixel_for_detect().map_or(Value::Null, |l| json!({"atPixel": enc(l.at_pixel), "tolerancePx": enc(l.tolerance_px)})),
            "getTupleGlyphs" => Value::Array(se.get_tuple_glyphs().iter().map(|g| segs_json(g)).collect()),
            // the project file, the JSON export and the spreadsheet, each built by its own module through the session's
            // seams (a JSON round trip on the generator's side, so a non-finite number reads as null)
            "__seams__" => {
                let project = match serialize_project(&*se, "data:image/png;base64,AA", Some("figure.png"), None, None, None, None) {
                    Ok(p) => p.to_json().to_value(),
                    Err(e) => json!({ "error": e }),
                };
                let json_export = se.get_plot_axes().map(|a| a.axes.clone()).map_or(Value::Null, |axes| {
                    let input = ExportAssemblyInput {
                        session: &*se,
                        axes: &axes,
                        config_id: se.get_config().id,
                        scope: ExportScope::All,
                        precision: PrecisionMode::Auto,
                        measures: &[],
                        heatmap_cells: None,
                        heatmap_key: None,
                        common_x: None,
                    };
                    serde_json::from_str(&build_export_json(&input)).unwrap()
                });
                let sheet: Vec<Value> = build_spreadsheet_series(&se.spreadsheet_points(), &se.sheet_dataset_infos(), &*se)
                    .iter()
                    .map(|r| {
                        json!({
                            "index": r.index, "name": r.name, "color": r.color, "active": r.active, "values": r.values, "display": r.display,
                            "roles": r.roles.iter().map(|x| x.map(|x| x.as_str())).collect::<Vec<_>>(), "supplied": r.supplied, "labels": r.labels,
                            "deltas": r.deltas, "pixelIndices": r.pixel_indices,
                            "errorColumns": r.error_columns.iter().map(|c| json!({"role": c.role.as_str(), "valueIndex": c.value_index, "label": c.label})).collect::<Vec<_>>(),
                            "errorValues": r.error_values,
                        })
                    })
                    .collect();
                let mut out = json!({ "project": project, "json": json_export, "sheet": sheet });
                if let (Value::Object(o), Value::Object(more)) = (&mut out, screen(&se)) {
                    o.extend(more);
                }
                out
            }
            "readCandleDirections" => {
                let (data, w, h) = unrle(&arg(0));
                json!(se.read_candle_directions(&data, w, h, arg(1).as_bool()))
            }
            _ => return None,
        })
    }
}

fn line_from(v: &Value) -> Vec<LinePoint> {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|p| LinePoint {
                    x: num(&p["x"]),
                    y: num(&p["y"]),
                    role: match p["role"].as_str() {
                        Some("bridged") => Some(LinePointRole::Bridged),
                        Some("shared") => Some(LinePointRole::Shared),
                        _ => None,
                    },
                    meta: p.get("meta").and_then(Value::as_object).cloned(),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn line_point_json(p: &LinePoint) -> Value {
    let mut o = json!({"x": enc(p.x), "y": enc(p.y), "role": p.role.map(|r| r.as_str())});
    if let Some(m) = &p.meta {
        o["meta"] = Value::Object(m.clone());
    }
    o
}

fn selection_from(v: &Value) -> Vec<(i64, i64)> {
    v.as_array().map(|a| a.iter().map(|x| (numish(&x["index"]) as i64, numish(&x["point"]) as i64)).collect()).unwrap_or_default()
}

fn opt_nums(v: &[Option<f64>]) -> Value {
    Value::Array(v.iter().map(|x| x.map_or(Value::Null, enc)).collect())
}

fn views_json(v: &[Option<plottracer_engine::axes_type_configs::DataPointView>]) -> Value {
    Value::Array(
        v.iter()
            .map(|p| {
                p.as_ref().map_or(Value::Null, |p| {
                    json!({"px": enc(p.px), "py": enc(p.py), "data": p.data.as_ref().map_or(Value::Null, |d| Value::Array(d.iter().map(|x| enc(*x)).collect()))})
                })
            })
            .collect(),
    )
}

fn segs_json(v: &[plottracer_engine::histogram_glyph::GlyphSegment]) -> Value {
    Value::Array(v.iter().map(|g| json!({"from": xy(g.from.x, g.from.y), "to": xy(g.to.x, g.to.y)})).collect())
}

fn export_value_json(v: &plottracer_core::model::export_values::ExportValue) -> Value {
    use plottracer_core::model::export_values::ExportValue;
    match v {
        ExportValue::Text(t) => json!(t),
        ExportValue::Num(n) => enc(*n),
        ExportValue::Null => Value::Null,
    }
}

fn xy(x: f64, y: f64) -> Value {
    json!({"x": enc(x), "y": enc(y)})
}

fn mode(v: &Value) -> PrecisionMode {
    if v.as_str() == Some("full") {
        PrecisionMode::Full
    } else {
        PrecisionMode::Auto
    }
}

fn rows_json(rows: &[Vec<Option<f64>>]) -> Value {
    Value::Array(rows.iter().map(|r| Value::Array(r.iter().map(|v| v.map_or(Value::Null, enc)).collect())).collect())
}

fn sparse_rows_json(rows: &[Option<Vec<Option<f64>>>]) -> Value {
    Value::Array(rows.iter().map(|r| r.as_ref().map_or(Value::Null, |r| Value::Array(r.iter().map(|v| v.map_or(Value::Null, enc)).collect()))).collect())
}

fn bar_json(b: &ErrorBarPoint) -> Value {
    let mut o = json!({"x": enc(b.x)});
    let mut put = |k: &str, v: Option<f64>| {
        if let Some(v) = v {
            o[k] = enc(v);
        }
    };
    put("y", b.y);
    put("yUpper", b.y_upper);
    put("yLower", b.y_lower);
    put("xLeft", b.x_left);
    put("xRight", b.x_right);
    if let Some(t) = b.tuple_index {
        o["tupleIndex"] = json!(t);
    }
    if let Some(v) = b.value_index {
        o["valueIndex"] = json!(v);
    }
    o
}

fn absent_json(a: &[AbsentEnd]) -> Value {
    Value::Array(a.iter().map(|e| json!({"at": xy(e.at.0, e.at.1), "side": e.side, "why": e.why.as_str()})).collect())
}

/// The generator's run-length image: [count, rgba as one 32-bit number] runs.
fn unrle(v: &Value) -> (Vec<u8>, usize, usize) {
    let w = v["width"].as_u64().unwrap() as usize;
    let h = v["height"].as_u64().unwrap() as usize;
    let runs = v["__rle__"].as_array().unwrap();
    let mut data = Vec::with_capacity(w * h * 4);
    for pair in runs.chunks(2) {
        let n = pair[0].as_u64().unwrap();
        let c = pair[1].as_u64().unwrap() as u32;
        for _ in 0..n {
            data.extend_from_slice(&c.to_be_bytes());
        }
    }
    (data, w, h)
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
fn the_tests_scripts_on_the_middle_types_match_the_typescript() {
    replay_scripts("engine_calibration_session_mid");
}

#[test]
fn seeded_walks_match_the_typescript() {
    replay_scripts("engine_calibration_session_seeded");
}

#[test]
fn seeded_walks_on_the_other_types_match_the_typescript() {
    replay_scripts("engine_calibration_session_seeded2");
}

/// What is answered otherwise since 3.5, number by number: the error of a bar counts from the bar's own value, where
/// PlotTracer 2 counted from whichever corner was placed first, often the baseline.
/// And since 3.6 the end of an error bar on a chart that lies down is upper or lower (4, 5, or 2, 3 of a bar) by its value,
/// where a drag by hand made it right or left.
/// (scripts, case, step, where, PlotTracer 2's answer, the answer now)
#[rustfmt::skip]
const SINCE_3_5: &[(&str, usize, usize, &str, f64, f64)] = &[
    ("engine_calibration_session_mid", 29, 20, "/ret/0/y", 0.0, 6.0),
    ("engine_calibration_session_mid", 155, 14, "/ret/0/y", 0.0, 6.0),
    ("engine_calibration_session_mid", 203, 13, "/ret/0/y", 0.0, 6.0),
    ("engine_calibration_session_mid", 205, 13, "/ret/0/y", 0.0, 6.0),
    ("engine_calibration_session_guided", 5, 21, "/ret/json/series/0/tuples/0/SD upper delta", 0.63, -2.07),
    ("engine_calibration_session_guided", 5, 21, "/ret/json/series/0/tuples/0/SD lower delta", -0.62, -3.32),
    ("engine_calibration_session_mid", 29, 21, "/ret/0/y", 0.0, 4.0),
    ("engine_calibration_session_mid", 155, 14, "/ret/1/y", 0.0, 4.0),
    ("engine_calibration_session_mid", 203, 13, "/ret/1/y", 0.0, 4.0),
    ("engine_calibration_session_mid", 205, 13, "/ret/1/y", 0.0, 2.0),
    ("engine_calibration_session_guided", 5, 23, "/ret/json/series/0/tuples/0/SD upper delta", 0.63, -2.07),
    ("engine_calibration_session_guided", 5, 23, "/ret/json/series/0/tuples/0/SD lower delta", -0.62, -3.32),
    ("engine_calibration_session_guided", 5, 26, "/ret/json/series/0/tuples/0/SD upper delta", 0.63, -2.07),
    ("engine_calibration_session_guided", 5, 26, "/ret/json/series/0/tuples/0/SD lower delta", -0.62, -3.32),
    ("engine_calibration_session_guided", 5, 28, "/ret/json/series/0/tuples/0/SD upper delta", 0.63, -2.07),
    ("engine_calibration_session_guided", 5, 28, "/ret/json/series/0/tuples/0/SD lower delta", -0.62, -3.32),
    ("engine_calibration_session_mid", 229, 11, "/obs/state.plotData.datasetColl.0.data.2/group", 5.0, 2.0),
    ("engine_calibration_session_mid", 229, 11, "/obs/state.plotData.datasetColl.0.data.3/group", 4.0, 3.0),
];

/// Two scripts are compared up to here. One names two errors on a lying candlestick chart: an end is upper where it was right,
/// and the series made for the second error has another name. The other's last step lists the two ends, which now come in
/// the other order.
const PARTED_3_6: [(&str, usize, usize); 2] = [("engine_calibration_session_seeded", 15, 31), ("engine_calibration_session_mid", 229, 12)];

/// And four up to where they read a bar whose first corner is over the mark between two names and whose middle is not: since
/// 3.8 it is of the name its middle is at.
const PARTED_3_8: [(&str, usize, usize); 4] =
    [("engine_calibration_session_mid", 3, 32), ("engine_calibration_session_mid", 218, 12), ("engine_calibration_session_mid", 272, 10), ("engine_calibration_session_mid", 323, 10)];

fn replay_scripts(name: &str) {
    let name_of_set = name;
    let cases = load(name);
    assert!(!cases.is_empty());
    let mut failures = Vec::new();
    let mut steps_total = 0;
    'cases: for (ci, c) in cases.iter().enumerate() {
        let ty = c.input["type"].as_str().unwrap();
        let mut config = config_by_id(ty).unwrap_or_else(|| panic!("no config {ty}"));
        // boxes and candles are read from the picture since 3.5; all else about them is as it was
        if config.auto_extract_kind == Some(AutoExtractKind::Boxes) {
            config.auto_extract_kind = Some(AutoExtractKind::None);
            config.auto_extract_refusal = Some(if ty == "boxplot" { "Auto-extract can\u{2019}t find a box\u{2019}s five values from its color - place its Whisker Lo/Q1/Median/Q3/Whisker Hi points by hand." } else { "Auto-extract can\u{2019}t find a candle\u{2019}s four values on its own - mark each candle by hand instead, and the walk will name each click as you go." });
        }
        let mut session = CalibrationSession::new(config);
        session.set_clock(Some(1709640000000.0), &Utc); // Date.UTC(2024, 2, 5, 12), the generator's frozen clock
        let mut run = Run { session, snaps: HashMap::new() };
        let mut prev: Map<String, Value> = Map::new();
        let ops = c.input["ops"].as_array().unwrap();
        let outs = c.output.as_array().unwrap();
        for (si, (op, expected)) in ops.iter().zip(outs).enumerate() {
            steps_total += 1;
            if PARTED_3_6.contains(&(name_of_set, ci, si)) || PARTED_3_8.contains(&(name_of_set, ci, si)) {
                continue 'cases;
            }
            let mut expected = expected.clone();
            for (_, _, _, at, was, is) in SINCE_3_5.iter().filter(|k| (k.0, k.1, k.2) == (name_of_set, ci, si)) {
                let v = expected.pointer_mut(at).unwrap_or_else(|| panic!("nothing at {at}"));
                assert_eq!(v.as_f64(), Some(*was), "case {ci} step {si} {at}");
                *v = json!(is);
            }
            let op = op.as_array().unwrap();
            let name = op[0].as_str().unwrap();
            let Some(mut ret) = run.call(si, name, &op[1..]) else {
                failures.push(format!("case {ci} ({ty}) step {si}: {name} not handled"));
                continue 'cases;
            };
            without_breaks(&mut ret);
            if let Some(d) = diff(&expected["ret"], &common::without_meets(ret.clone()), 0.0, "ret") {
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
            if let Some(d) = diff(&expected["obs"], &common::without_meets(Value::Object(delta)), 0.0, "obs") {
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

// ---------------------------------------------------------------------------------------------------------------
// The screen's seams, in the generator's shape (a JSON round trip there, so a non-finite number reads as null and an
// absent member is not written)
// ---------------------------------------------------------------------------------------------------------------

/// A number after `JSON.parse(JSON.stringify(x))`.
fn jn(x: f64) -> Value {
    if x.is_finite() {
        enc(x)
    } else {
        Value::Null
    }
}

fn jpt(x: f64, y: f64) -> Value {
    json!({"x": jn(x), "y": jn(y)})
}

fn marker_jsonish(m: &plottracer_engine::canvas_overlays::CanvasMarker) -> Value {
    let mut o = json!({"id": m.id, "x": jn(m.x), "y": jn(m.y), "label": m.label, "color": m.color});
    let mut set = |k: &str, v: Value| {
        o[k] = v;
    };
    if let Some(b) = m.draggable {
        set("draggable", json!(b));
    }
    if let Some(b) = m.selected {
        set("selected", json!(b));
    }
    if let Some(k) = m.kind {
        set("kind", json!(k.as_str()));
    }
    if let Some(b) = m.click_through {
        set("clickThrough", json!(b));
    }
    if let Some(p) = &m.label_away {
        set("labelAway", jpt(p.x, p.y));
    }
    if let Some(b) = m.label_below {
        set("labelBelow", json!(b));
    }
    if let Some(b) = m.label_muted {
        set("labelMuted", json!(b));
    }
    if let Some(c) = &m.label_color {
        set("labelColor", json!(c));
    }
    if let Some(r) = m.radius {
        set("radius", jn(r));
    }
    if let Some(d) = &m.drag_line {
        set("dragLine", json!({"origin": jpt(d.origin.x, d.origin.y), "direction": jpt(d.direction.x, d.direction.y)}));
    }
    o
}

fn dividers_json(g: &plottracer_engine::heatmap_run::HeatmapState) -> Value {
    json!({"xDividers": g.x_dividers.iter().map(|x| jn(*x)).collect::<Vec<_>>(), "yDividers": g.y_dividers.iter().map(|x| jn(*x)).collect::<Vec<_>>()})
}

fn opt_string(o: Option<String>) -> Value {
    o.map_or(Value::Null, Value::String)
}

/// The legend the generator plans auto-extract against.
fn plan_entries() -> Vec<plottracer_engine::legend_read::LegendEntry> {
    use plottracer_core::algorithms::find_lines::ink::Box as IBox;
    use plottracer_engine::legend_read::{LegendEntry, SampleKind};
    let e = |name: &str, colour: Option<[f64; 3]>, sample: Option<SampleKind>, y: f64| LegendEntry {
        name: name.to_string(),
        colour,
        sample,
        text_box: IBox { x0: 0.0, y0: y, x1: 10.0, y1: y },
        sample_box: None,
    };
    vec![
        e("Series 1", Some([200.0, 30.0, 30.0]), Some(SampleKind::Line), 0.0),
        e("Bee", Some([30.0, 30.0, 200.0]), Some(SampleKind::Marker), 10.0),
        e("", Some([30.0, 30.0, 200.0]), Some(SampleKind::Marker), 20.0),
        e("Fresh", Some([30.0, 160.0, 30.0]), None, 30.0),
        e("None", None, None, 40.0),
        e("", Some([255.0, 127.0, 14.0]), None, 50.0),
    ]
}

/// What the screen draws and says from the session's state, as the generator's `screen` builds it.
fn screen(se: &CalibrationSession) -> Value {
    use plottracer_engine::auto_extract::{auto_extract_all_greyed, auto_extract_tools, plan_auto_extract, AutoExtractStep, ReadInto};
    use plottracer_engine::calibration_session::{GuidanceUi, OverlayUi};
    use plottracer_engine::guidance_tip::no_points_hint;
    use plottracer_engine::heatmap_run::{heatmap_axis_kinds, heatmap_band_counts, heatmap_bounds, heatmap_grid_to_params, initial_grid_for, resolve_heatmap_grid};
    use plottracer_engine::tool_mode::{auto_extract_modes_for, data_extraction_tool_greyed, data_extraction_tools_for, find_lines_kind, ToolMode, DATA_EXTRACTION_TOOLS};

    let n = se.get_data_points().len();
    let ai = se.get_active_dataset_index() as i64;
    let first_handle = se.get_placed_points().0.first().map(|(k, _)| k.clone());
    let pair: Vec<usize> = if n > 1 { vec![0, 1] } else { vec![] };
    let ui = |mode: &'static str, open: bool, handle: Option<&str>, active: Option<usize>, selected: &[usize]| {
        let ui = OverlayUi {
            mode,
            calibration_card_open: open,
            active_handle_key: handle,
            active_point_index: active,
            selected_point_indices: selected,
            error_target_index: ai,
            pending_pixel_color: "#pending",
            fallback_color: "#fallback",
        };
        Value::Array(se.canvas_markers(&ui).iter().map(marker_jsonish).collect())
    };
    let last = n.checked_sub(1);
    let markers = json!([
        ui("place-point", false, None, last, &[]),
        ui("select", false, None, None, &pair),
        ui("calibrate", true, first_handle.as_deref(), None, &[]),
        ui("error-bars", false, None, if n > 0 { Some(0) } else { None }, &[]),
    ]);
    let lines: Vec<Value> = se
        .series_lines("#fallback")
        .iter()
        .map(|l| json!({"color": l.color, "runs": l.runs.iter().map(|r| r.iter().map(|p| jpt(p.x, p.y)).collect::<Vec<_>>()).collect::<Vec<_>>()}))
        .collect();
    let glyphs: Vec<Value> = se
        .category_aid_glyphs()
        .iter()
        .map(|g| {
            json!({
                "markerId": g.marker_id,
                "segments": g.segments.iter().map(|s| json!({"from": jpt(s.from.x, s.from.y), "to": jpt(s.to.x, s.to.y)})).collect::<Vec<_>>(),
                "grip": g.grip.as_ref().map_or(Value::Null, |p| jpt(p.x, p.y)),
                "color": g.color,
            })
        })
        .collect();
    let category = json!({"glyphs": glyphs, "markers": se.category_tick_markers(None).iter().map(marker_jsonish).collect::<Vec<_>>()});

    let tm = se.tool_mode_config();
    let tools: Vec<Value> = [false, true]
        .iter()
        .map(|&by_hand| {
            json!({
                "applies": data_extraction_tools_for(&tm, by_hand).iter().map(|m| m.as_str()).collect::<Vec<_>>(),
                "greyed": DATA_EXTRACTION_TOOLS.iter().map(|&m| opt_string(data_extraction_tool_greyed(m, &tm, by_hand))).collect::<Vec<_>>(),
            })
        })
        .collect();
    let tool_mode = json!({
        "tools": tools,
        "autoModes": auto_extract_modes_for(tm.auto_extract_kind, Some(&tm.id)).iter().map(|m| m.as_str()).collect::<Vec<_>>(),
        "findLines": find_lines_kind(&tm.id).map(|k| k.as_str()),
    });
    let p = se.capture_progress();
    let progress = json!({"text": p.text, "filled": p.filled, "slots": p.slots, "incompleteElsewhere": p.incomplete_elsewhere});

    let heatmap = match (se.heatmap_meta(), se.data_projector()) {
        (Some(meta), Some(projector)) => {
            let carrier = se.heatmap_frame_carrier(&meta).unwrap();
            let kinds = heatmap_axis_kinds(&carrier);
            let bounds = heatmap_bounds(&carrier);
            let counts = heatmap_band_counts(&carrier);
            let frame = se.heatmap_axis_frame(Some(&projector));
            let grid = bounds.map(|b| initial_grid_for(b, counts));
            let params = grid.as_ref().zip(frame.as_ref()).and_then(|(g, f)| heatmap_grid_to_params(g, f));
            let resolved = params.as_ref().zip(frame.as_ref()).and_then(|(p, f)| resolve_heatmap_grid(p, f));
            json!({
                "kinds": {"x": kinds.x.as_str(), "y": kinds.y.as_str()},
                "bounds": bounds.map_or(Value::Null, |(a, b, c, d)| json!({"xMin": jn(a), "xMax": jn(b), "yMin": jn(c), "yMax": jn(d)})),
                "counts": {"columns": jn(counts.0), "rows": jn(counts.1)},
                "frame": frame.as_ref().map_or(Value::Null, |f| json!({"x": [jn(f.x[0]), jn(f.x[1])], "y": [jn(f.y[0]), jn(f.y[1])]})),
                "grid": grid.as_ref().map_or(Value::Null, dividers_json),
                "params": params.as_ref().map_or(Value::Null, |p| json!({"x": p.x.iter().map(|x| jn(*x)).collect::<Vec<_>>(), "y": p.y.iter().map(|x| jn(*x)).collect::<Vec<_>>()})),
                "resolved": resolved.as_ref().map_or(Value::Null, dividers_json),
            })
        }
        _ => Value::Null,
    };

    let facts = se.guidance_facts();
    let has_placed = !se.get_placed_points().0.is_empty();
    let last_anchor = facts.roles.iter().rposition(|r| *r == Some(plottracer_engine::calibration_session::PointRole::Anchor));
    let active = [last, None, None, None, last_anchor];
    let tips: Vec<Value> = [ToolMode::PlacePoint, ToolMode::Calibrate, ToolMode::Select, ToolMode::Extract, ToolMode::Interpolate]
        .iter()
        .enumerate()
        .map(|(k, &mode)| {
            let gu = GuidanceUi {
                canvas_has_image: true,
                marks_hidden: false,
                heatmap_has_grid: false,
                heatmap_has_cells: false,
                heatmap_cell_picked: false,
                mode,
                figure_captured: true,
                eyedropper: None,
                crop_mode: false,
                has_crop_rect: false,
                has_active_measure: false,
                setting_scale: false,
                pending_measure_count: 0,
                has_scale_draft: false,
                measure_error: None,
                measure_tool: None,
                has_colour_key: false,
                measure_scale_unit: None,
                pixel_reused_from: None,
                selected_point_count: if k == 2 { n.min(2) } else { 0 },
                active_point_index: active[k],
                has_active_handle: k == 1 && has_placed,
            };
            json!(plottracer_engine::guidance_tip::guidance_tip(&facts.tip_input(&gu)))
        })
        .collect();
    let gc = se.guidance_config();
    let hints: Vec<Value> = [ToolMode::PlacePoint, ToolMode::ColorTrace, ToolMode::FindLines].iter().map(|&m| json!(no_points_hint(m, &gc, false))).collect();

    let ac = se.auto_extract_config();
    let plan: Vec<Value> = plan_auto_extract(&ac, &plan_entries(), &se.plan_series())
        .iter()
        .map(|st| match st {
            AutoExtractStep::Read { entry, name, colour, tool, into, shares } => {
                let mut o = json!({"entry": entry, "name": name, "colour": [jn(colour[0]), jn(colour[1]), jn(colour[2])], "tool": tool.as_str(),
                    "into": match into { ReadInto::Series(k) => json!(k), ReadInto::New => json!("new") }});
                if let Some(s) = shares {
                    o["shares"] = json!(s);
                }
                o
            }
            AutoExtractStep::ReadWith { entry, name, read_with } => json!({"entry": entry, "name": name, "readWith": read_with}),
            AutoExtractStep::Skip { entry, name, skip } => json!({"entry": entry, "name": name, "skip": skip}),
        })
        .collect();
    let greyed: Vec<Value> = [false, true].iter().map(|&b| json!(auto_extract_all_greyed(&ac, b))).collect();
    let auto = json!({
        "tools": auto_extract_tools(&ac).iter().map(|t| t.as_str()).collect::<Vec<_>>(),
        "greyed": greyed,
        "plan": plan,
    });
    json!({"markers": markers, "lines": lines, "category": category, "toolMode": tool_mode, "progress": progress, "heatmap": heatmap,
        "tips": tips, "hints": hints, "auto": auto})
}

#[test]
fn guided_scripts_match_the_typescript() {
    replay_scripts("engine_calibration_session_guided");
}
