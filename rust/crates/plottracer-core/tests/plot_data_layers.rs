mod common;
use common::*;
use plottracer_core::model::plot_data_layers::*;
use serde_json::Value;

/// Readers of loose JSON; everything they keep is a copy of a number in the file or `Number()` of one, so exact.
#[test]
fn matches_the_typescript() {
    replay("plot_data_layers", 0.0, |c| {
        let raw = c.input.get("raw");
        Some(match c.fn_name.as_str() {
            "readHeatmapLayer" => read_heatmap_layer(raw).map_or(Value::Null, |l| l.to_json().to_value()),
            "readNotDataRegions" => Value::Array(read_not_data_regions(raw).iter().map(|r| r.to_json().to_value()).collect()),
            "readDataArea" => read_data_area(raw).map_or(Value::Null, |a| a.to_json().to_value()),
            _ => return None,
        })
    });
}
