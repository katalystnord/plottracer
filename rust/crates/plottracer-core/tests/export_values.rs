mod common;
use common::*;
use plottracer_core::model::dataset::{PixelMetadata, PixelPoint};
use plottracer_core::model::date_conversion::{Clock, MonthNames, Utc};
use plottracer_core::model::export_precision::{PixelReadableAxes, PrecisionMode};
use plottracer_core::model::export_values::*;
use plottracer_core::model::plot_data_axes::{axes_from_entry, AnyAxes};
use serde_json::{json, Value};

/// An axes whose readings are replaced, as the unit tests patch `pixelToData` to reach the guards.
struct Overridden {
    inner: AnyAxes,
    values: Vec<f64>,
}

impl PixelReadableAxes for Overridden {
    fn pixel_to_data(&self, _px: f64, _py: f64) -> Vec<f64> {
        self.values.clone()
    }
}

impl ExportableAxes for Overridden {
    fn get_axes_labels(&self) -> Vec<String> {
        self.inner.get_axes_labels()
    }
    fn export_layout(&self) -> ExportLayout {
        self.inner.export_layout()
    }
}

fn cell(v: &ExportValue) -> Value {
    match v {
        ExportValue::Text(s) => Value::String(s.clone()),
        ExportValue::Num(x) => enc(*x),
        ExportValue::Null => Value::Null,
    }
}

#[test]
fn matches_the_typescript() {
    replay("export_values", 1e-9, |c| {
        if c.fn_name != "valueAtPixel" {
            return None;
        }
        let clock = Clock::new(num(&c.input["now"]), &Utc);
        let inner = axes_from_entry(&c.input["entry"], &clock).unwrap().unwrap().axes;
        let overridden;
        let axes: &dyn ExportableAxes = match c.input["override"].as_array() {
            Some(values) => {
                overridden = Overridden { inner, values: values.iter().map(num).collect() };
                &overridden
            }
            None => {
                overridden = Overridden { inner, values: Vec::new() };
                &overridden.inner
            }
        };
        let pixels: Vec<PixelPoint> = c.input["pixels"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| PixelPoint {
                x: num(&p["x"]),
                y: num(&p["y"]),
                metadata: match &p["metadata"] {
                    Value::String(s) if s == "__absent__" => PixelMetadata::Absent,
                    Value::Null => PixelMetadata::Null,
                    Value::Object(m) => PixelMetadata::Map(m.clone()),
                    other => panic!("metadata {other}"),
                },
            })
            .collect();
        let row = |p: &PixelPoint, mode| Value::Array(value_at_pixel(axes, p, mode, &MonthNames::ENGLISH).iter().map(cell).collect());
        Some(json!({
            "labels": export_labels_for(axes),
            "auto": pixels.iter().map(|p| row(p, PrecisionMode::Auto)).collect::<Vec<_>>(),
            "full": pixels.iter().map(|p| row(p, PrecisionMode::Full)).collect::<Vec<_>>(),
        }))
    });
}
