mod common;
use common::*;
use plottracer_engine::export_naming::*;
use plottracer_engine::table_formats::TableFormat;
use serde_json::Value;

/// A string argument, or None for null and undefined.
fn opt_str(v: &Value) -> Option<&str> {
    match v {
        Value::String(s) if s == "__undefined__" => None,
        Value::String(s) => Some(s),
        _ => None,
    }
}

#[test]
fn matches_the_typescript() {
    replay("engine_export_naming", 0.0, |c| {
        Some(Value::String(match c.fn_name.as_str() {
            "EXPORT_FILTER_NAMES" => {
                let id = c.input.as_str().unwrap();
                let f = if id == "json" { NamedExportFormat::Json } else { NamedExportFormat::Table(TableFormat::from_id(id)?) };
                export_filter_name(f).to_string()
            }
            "exportBaseName" => export_base_name(opt_str(&c.input["image"]), opt_str(&c.input["source"])),
            _ => return None,
        }))
    });
}
