mod common;
use common::*;
use plottracer_core::model::date_conversion::{Clock, Utc};
use plottracer_core::model::plot_data_axes::axes_type_name;
use plottracer_engine::base64::base64_to_bytes;
use plottracer_engine::import_registry::*;
use plottracer_engine::starry_import::ImportError;
use serde_json::{json, Value};

const PROBES: [(f64, f64); 2] = [(120.0, 480.0), (300.0, 250.0)];

fn failed(e: ImportError) -> Value {
    match e {
        ImportError::Refused(m) => json!({ "error": m }),
        ImportError::Threw(m) => json!({ "threw": m }),
    }
}

fn opened(f: ImportedFigure) -> Value {
    let probes: Vec<Value> =
        PROBES.iter().map(|&(x, y)| json!(f.axes.axes.as_axes().pixel_to_data(x, y).into_iter().map(enc).collect::<Vec<_>>())).collect();
    json!({
        "configId": f.config_id,
        "axes": { "name": f.axes.name, "type": axes_type_name(&f.axes.axes), "probes": probes },
        "datasets": f.datasets.iter().map(|d| json!([d.name, d.get_count()])).collect::<Vec<_>>(),
        "imageDataURL": f.image_data_url,
        "notes": f.notes,
    })
}

#[test]
fn matches_the_typescript() {
    // Exact: the format chosen, figure lists, refusals and every opened figure.
    replay("engine_import_registry", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "identify" => {
                let bytes = base64_to_bytes(i[0].as_str().unwrap()).unwrap();
                let clock = Clock::new(num(&i[1]), &Utc);
                let Some(format) = identify_project(&bytes) else { return Some(json!({ "id": null })) };
                let Some(listed) = list_project(format.id, &bytes, &clock) else { return Some(json!({ "id": format.id.as_str() })) };
                let listed = match listed {
                    Err(e) => return Some(json!({ "id": format.id.as_str(), "listed": failed(e) })),
                    Ok(l) => l,
                };
                let figures = listed.figures();
                let mut indexes: Vec<i64> = figures.iter().map(|f| f.index as i64).collect();
                indexes.push(99);
                json!({
                    "id": format.id.as_str(),
                    "listed": {
                        "figures": figures.iter().map(|f| json!({
                            "index": f.index,
                            "name": f.name,
                            "configId": f.config_id,
                            "unsupportedReason": f.unsupported_reason,
                            "datasetNames": f.dataset_names,
                        })).collect::<Vec<_>>(),
                        "opened": indexes.iter().map(|&k| listed.open(k, &clock).map_or_else(failed, opened)).collect::<Vec<_>>(),
                    },
                })
            }
            "table" => json!({
                "formats": IMPORT_FORMATS.iter().map(|f| json!([f.id.as_str(), f.display_name, f.extensions, f.id != ImportFormatId::PlotTracer])).collect::<Vec<_>>(),
                "message": unsupported_file_message(),
                "extensions": import_dialog_extensions(),
            }),
            _ => return None,
        })
    });
}
