mod common;
use common::*;
use plottracer_engine::table_formats::*;
use serde_json::Value;

fn cell(v: &Value) -> Cell {
    match v {
        Value::String(s) if s != "NaN" && s != "Infinity" && s != "-Infinity" => Cell::Text(s.clone()),
        other => Cell::Num(num(other)),
    }
}

fn cells(v: &Value) -> Vec<Cell> {
    v.as_array().unwrap().iter().map(cell).collect()
}

fn section(v: &Value) -> TableSection {
    TableSection {
        title: v.get("title").map(|t| t.as_str().unwrap().to_string()),
        header: cells(&v["header"]),
        rows: v["rows"].as_array().unwrap().iter().map(cells).collect(),
    }
}

#[test]
fn matches_the_typescript() {
    replay("engine_table_formats", 0.0, |c| {
        Some(Value::String(match c.fn_name.as_str() {
            "TABLE_FORMAT_EXTENSION" => TableFormat::from_id(c.input.as_str().unwrap())?.extension().to_string(),
            "renderTable" => {
                let sections: Vec<TableSection> = c.input["sections"].as_array().unwrap().iter().map(section).collect();
                let format = TableFormat::from_id(c.input["format"].as_str().unwrap())?;
                render_table(&sections, format, RenderOptions { decimal_comma: c.input["decimalComma"].as_bool().unwrap() })
            }
            _ => return None,
        }))
    });
}
