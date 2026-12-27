mod common;
use common::*;
use plottracer_core::model::category_axis::CategoryAxis;
use plottracer_core::model::dataset::Dataset;
use plottracer_core::model::date_conversion::{Clock, Utc};
use plottracer_core::model::plot_data_axes::PlotAxes;
use plottracer_core::model::plot_data_format::{HeatmapLayer, Json, NotDataRegion, Rect};
use plottracer_engine::project_file::*;
use serde_json::{json, Value};

/// A session with no axes, to check the refusal to save an uncalibrated figure.
struct Uncalibrated(CategoryAxis);
impl ProjectSession for Uncalibrated {
    fn plot_axes(&self) -> Option<&PlotAxes> {
        None
    }
    fn category_axis(&self) -> &CategoryAxis {
        &self.0
    }
    fn heatmap_layer(&self) -> Option<&HeatmapLayer> {
        None
    }
    fn not_data_regions(&self) -> Vec<NotDataRegion> {
        Vec::new()
    }
    fn data_area(&self) -> Option<Rect> {
        None
    }
    fn datasets(&self) -> &[Dataset] {
        &[]
    }
}

fn clock(v: &Value) -> Clock<'static> {
    Clock::new(num(v), &Utc)
}

fn err(e: String) -> Value {
    json!({ "error": e })
}

fn written_back(res: &DeserializedProject) -> Value {
    let measures = Measures { measurements: res.measurements.clone(), scale: res.measure_scale.clone() };
    let stamp = ProjectStamp { app_version: res.app_version.clone(), saved_at: res.saved_at.clone() };
    match serialize_project(res, &res.image_data_url, res.image_file_name.as_deref(), Some(&measures), Some(&res.provenance), None, Some(&stamp)) {
        Ok(f) => json!(f.to_json().stringify()),
        Err(e) => err(e),
    }
}

fn describe(res: Result<DeserializedProject, String>) -> Value {
    let res = match res {
        Ok(r) => r,
        Err(e) => return err(e),
    };
    json!({
        "configId": res.config_id,
        "notice": res.notice,
        "datasets": res.datasets.len(),
        "imageDataURL": res.image_data_url,
        "imageFileName": res.image_file_name,
        "measurements": res.measurements.iter().map(Json::to_value).collect::<Vec<_>>(),
        "measureScale": res.measure_scale.as_ref().map(|s| json!({ "unitPerPx": s.unit_per_px, "unit": s.unit })),
        "provenance": res.provenance.to_json().to_value(),
        "appVersion": res.app_version,
        "savedAt": res.saved_at,
        "text": written_back(&res),
    })
}

fn opt_str(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str).map(str::to_string)
}

/// A provenance object exactly as given (serializeProject writes the caller's object, not a read one).
fn provenance_given(v: &Value) -> Option<Provenance> {
    if v.is_null() {
        return None;
    }
    let source = v.get("source").map(|s| ProvenanceSource {
        name: opt_str(s.get("name")),
        page: s.get("page").and_then(Value::as_f64),
        page_transform: s.get("pageTransform").map(|t| {
            let t: Vec<f64> = t.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
            [t[0], t[1], t[2], t[3], t[4], t[5]]
        }),
    });
    let edits = v.get("edits").map(|e| e.as_array().unwrap().iter().map(Json::from_value).collect());
    Some(Provenance { source, edits })
}

fn stamp_given(v: &Value) -> Option<ProjectStamp> {
    (!v.is_null()).then(|| ProjectStamp { app_version: opt_str(v.get("appVersion")), saved_at: opt_str(v.get("savedAt")) })
}

fn measures_given(v: &Value) -> Option<Measures> {
    (!v.is_null()).then(|| Measures {
        measurements: v["measurements"].as_array().unwrap().iter().map(Json::from_value).collect(),
        scale: (!v["scale"].is_null()).then(|| MeasureScale {
            unit_per_px: v["scale"]["unitPerPx"].as_f64().unwrap(),
            unit: v["scale"]["unit"].as_str().unwrap().to_string(),
        }),
    })
}

#[test]
fn matches_the_typescript() {
    let none = Uncalibrated(CategoryAxis::default());
    // Exact: written text byte for byte, notices and every layer as read.
    replay("engine_project_file", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "deserializeProject" => describe(deserialize_project(&i[0], &clock(&i[1]))),
            "isMultiFigureProject" => json!(is_multi_figure_project(&i[0])),
            "deserializeMultiFigureProject" => match deserialize_multi_figure_project(&i[0], &clock(&i[1])) {
                Err(e) => err(e),
                Ok(m) => json!({
                    "figures": m.figures.into_iter().map(|f| json!({ "name": f.name, "figure": describe(Ok(f.project)) })).collect::<Vec<_>>(),
                    "activeFigure": m.active_figure,
                    "appVersion": m.app_version,
                    "savedAt": m.saved_at,
                }),
            },
            "serializeProject" => {
                let base = deserialize_project(&i[0], &clock(&i[1])).unwrap();
                let session: &dyn ProjectSession = if i[6].as_bool().unwrap() { &none } else { &base };
                let out = serialize_project(
                    session,
                    "data:image/png;base64,QQ==",
                    i[2].as_str(),
                    measures_given(&i[3]).as_ref(),
                    provenance_given(&i[4]).as_ref(),
                    None,
                    stamp_given(&i[5]).as_ref(),
                );
                match out {
                    Ok(f) => json!(f.to_json().stringify()),
                    Err(e) => err(e),
                }
            }
            "serializeMultiFigureProject" => {
                let figures = match i[0]["figures"].as_array() {
                    Some(f) if f.is_empty() => Vec::new(),
                    _ => deserialize_multi_figure_project(&i[0], &clock(&i[1])).unwrap().figures,
                };
                let unc = i[4].as_bool().unwrap();
                let to_save: Vec<FigureToSave> = figures
                    .iter()
                    .enumerate()
                    .map(|(k, f)| FigureToSave {
                        graph: None,
                        source: Default::default(),
                        name: f.name.clone(),
                        session: if unc && k == 1 { &none } else { &f.project },
                        image_data_url: f.project.image_data_url.clone(),
                        image_file_name: f.project.image_file_name.clone(),
                        measures: Some(Measures { measurements: f.project.measurements.clone(), scale: f.project.measure_scale.clone() }),
                        provenance: Some(f.project.provenance.clone()),
                    })
                    .collect();
                match serialize_multi_figure_project(&to_save, num(&i[2]), None, stamp_given(&i[3]).as_ref()) {
                    Ok(f) => json!(f.to_json().stringify()),
                    Err(e) => err(e),
                }
            }
            _ => return None,
        })
    });
}
