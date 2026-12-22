mod common;
use common::*;
use plottracer_core::algorithms::geometry::GeometryResult;
use plottracer_core::model::axes::xy::XYAxes;
use plottracer_core::model::calibration::{CalValue, Calibration};
use plottracer_core::model::dataset::{Dataset, PixelMetadata};
use plottracer_core::model::date_conversion::EPOCH_UTC;
use plottracer_core::model::plot_data_axes::AnyAxes;
use plottracer_core::model::plot_data_format::Json;
use plottracer_engine::geometry_panel::*;
use serde_json::{json, Map, Value};

/// Rebuilds the generator's figure (`build` in engine_curve_fit_panel.gen.ts) through the same model APIs.
fn build(spec: &Value) -> (Dataset, AnyAxes) {
    let mut cal = Calibration::new(Some(2));
    for p in spec["calib"].as_array().unwrap() {
        let s = |k: usize| Some(CalValue::Str(p[k].as_str().unwrap().to_string()));
        cal.add_point(num(&p[0]), num(&p[1]), s(2), s(3), None);
    }
    let mut axes = XYAxes::new();
    axes.calibrate(&cal, spec["logX"].as_bool().unwrap(), spec["logY"].as_bool().unwrap(), false, &EPOCH_UTC);
    let mut ds = Dataset::new(None);
    for p in spec["pixels"].as_array().unwrap() {
        ds.add_pixel(num(&p[0]), num(&p[1]), PixelMetadata::Absent);
    }
    ds.set_slot_names(spec["slots"].as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect());
    for t in 0..spec["ntuples"].as_i64().unwrap() {
        ds.add_empty_tuple_at(t);
    }
    for e in spec["tuples"].as_array().unwrap() {
        ds.add_to_tuple_at(e[0].as_i64().unwrap(), e[1].as_i64().unwrap(), e[2].as_i64().unwrap()).unwrap();
    }
    ds.set_metadata(spec["meta"].as_object().unwrap().clone());
    (ds, AnyAxes::XY(axes))
}

fn geometry_enc(g: &GeometryResult) -> Value {
    json!({
        "arcLength": enc(g.arc_length),
        "area": enc(g.area),
        "areaLabel": g.area_label,
        "perPoint": g.per_point.iter().map(|p| json!({
            "x": enc(p.x), "y": enc(p.y), "cumulativeLength": enc(p.cumulative_length), "curvature": enc(p.curvature),
        })).collect::<Vec<_>>(),
        "maxCurvature": { "value": enc(g.max_curvature.0), "index": g.max_curvature.1 },
    })
}

fn state_enc(got: Option<GeometryState>) -> Value {
    json!({ "present": got.is_some(), "closed": got.is_some_and(|s| s.closed) })
}

#[test]
fn matches_the_typescript() {
    // Exact: numbers bit for bit (core's geometry is checked bit-exact), strings character for character.
    replay("engine_geometry_panel", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "runGeometry" => {
                let (ds, axes) = build(&i[0]);
                match run_geometry(&ds, &axes, i[1].as_bool().unwrap()) {
                    Ok(g) => json!({ "geometry": geometry_enc(&g) }),
                    Err(e) => json!({ "error": e }),
                }
            }
            "geometrySummary" => {
                let (ds, axes) = build(&i[0]);
                json!(geometry_summary(&run_geometry(&ds, &axes, i[1].as_bool().unwrap()).unwrap()))
            }
            "setGeometryState" => {
                let mut ds = Dataset::new(None);
                ds.set_metadata(i[0].as_object().unwrap().clone());
                let state = i[1].get("closed").map(|c| GeometryState { closed: c.as_bool().unwrap() });
                set_geometry_state(&mut ds, state);
                let got = get_geometry_state(&ds);
                let mut out = state_enc(got);
                out["stored"] = json!(Json::from_map(&ds.get_metadata()).stringify());
                out
            }
            "getGeometryState" => {
                let mut ds = Dataset::new(None);
                if i[0] != "__absent__" {
                    let mut m = Map::new();
                    m.insert("geometry".into(), i[0].clone());
                    ds.set_metadata(m);
                }
                state_enc(get_geometry_state(&ds))
            }
            _ => return None,
        })
    });
}
