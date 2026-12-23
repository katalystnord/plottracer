mod common;
use common::*;
use plottracer_core::model::dataset::Dataset;
use plottracer_core::model::date_conversion::{Clock, Utc};
use plottracer_core::model::plot_data_axes::{axes_type_name, PlotAxes};
use plottracer_engine::base64::{base64_to_bytes, bytes_to_base64};
use plottracer_engine::wpd_import::*;
use serde_json::{json, Value};

const PROBES: [(f64, f64); 2] = [(120.0, 480.0), (300.0, 250.0)];

fn clock(v: &Value) -> Clock<'static> {
    Clock::new(num(v), &Utc)
}

fn figures_json(figures: &[WpdFigure]) -> Value {
    json!(figures
        .iter()
        .map(|f| json!({
            "index": f.index,
            "loadedIndex": f.loaded_index,
            "file": enc(f.file),
            "name": f.name,
            "axesType": f.axes_type,
            "configId": f.config_id,
            "unsupportedReason": f.unsupported_reason,
            "datasetNames": f.dataset_names,
        }))
        .collect::<Vec<_>>())
}

fn axes_json(a: &PlotAxes) -> Value {
    let probes: Vec<Vec<f64>> = PROBES.iter().map(|&(x, y)| a.axes.as_axes().pixel_to_data(x, y)).collect();
    json!({ "name": a.name, "type": axes_type_name(&a.axes), "probes": probes.iter().map(|p| p.iter().map(|&v| enc(v)).collect::<Vec<_>>()).collect::<Vec<_>>() })
}

fn datasets_json(ds: &[Dataset]) -> Value {
    json!(ds.iter().map(|d| json!([d.name, d.get_count()])).collect::<Vec<_>>())
}

#[test]
fn matches_the_typescript() {
    // Exact: figure lists, refusals, opened axes read at two probes, datasets, images and notes.
    replay("engine_wpd_import", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "listWpdFigures" => match list_wpd_figures(&i[0], &clock(&i[1])) {
                Err(e) => json!({ "error": e }),
                Ok((pd, figures)) => {
                    let mut indexes: Vec<f64> = figures.iter().map(|f| f.index as f64).collect();
                    indexes.push(figures.len() as f64 + 2.0);
                    let opened: Vec<Value> = indexes
                        .iter()
                        .map(|&k| match import_wpd_figure(&pd, &figures, k) {
                            Err(e) => json!({ "error": e }),
                            Ok(f) => json!({ "configId": f.config_id, "axes": axes_json(&f.axes), "datasets": datasets_json(&f.datasets) }),
                        })
                        .collect();
                    json!({ "figures": figures_json(&figures), "opened": opened })
                }
            },
            "readWpdArchive" => match read_wpd_archive(&base64_to_bytes(i[0].as_str().unwrap()).unwrap()) {
                Err(e) => json!({ "error": e }),
                Ok(a) => json!({
                    "json": a.wpd_json,
                    "images": a.images.iter().map(|im| json!([im.name, im.mime, bytes_to_base64(&im.bytes)])).collect::<Vec<_>>(),
                }),
            },
            "listWpdProject" => match list_wpd_project(&base64_to_bytes(i[0].as_str().unwrap()).unwrap(), &clock(&i[1])) {
                Err(e) => json!({ "error": e }),
                Ok(p) => {
                    let mut indexes: Vec<f64> = p.figures.iter().map(|f| f.index as f64).collect();
                    indexes.push(99.0);
                    let opened: Vec<Value> = indexes
                        .iter()
                        .map(|&k| match p.open(k) {
                            Err(e) => json!({ "error": e }),
                            Ok(f) => json!({
                                "configId": f.config_id,
                                "axes": axes_json(&f.axes),
                                "datasets": datasets_json(&f.datasets),
                                "imageDataURL": f.image_data_url,
                                "notes": f.notes,
                            }),
                        })
                        .collect();
                    json!({ "figures": figures_json(&p.figures), "opened": opened })
                }
            },
            _ => return None,
        })
    });
}
