//! Replays rust/golden/data/plot_data.json: PlotData's readers (version 3 and 4), its writer and its relationship
//! layer, against the TypeScript (core/plotData.ts, plotDataWrite.ts, plotDataReadV3.ts, plotDataReadV4.ts).
mod common;
use common::*;
use plottracer_core::model::color::Channel;
use plottracer_core::model::connected_points::ConnectedPoints;
use plottracer_core::model::dataset::PixelMetadata;
use plottracer_core::model::date_conversion::{Clock, Utc};
use plottracer_core::model::plot_data::*;
use plottracer_core::model::plot_data_axes::*;
use plottracer_core::model::plot_data_format::Json;
use plottracer_core::model::plot_data_layers::*;
use plottracer_core::model::plot_data_read_v4::{Member, ReadDocument, ReadGroup};
use serde_json::{json, Map, Value};
use std::cell::Cell;

const PROBES: [(f64, f64); 3] = [(0.0, 0.0), (123.5, 456.25), (400.0, 300.0)];
const UNDEF: &str = "__undefined__";

fn enc_json(j: &Json) -> Value {
    match j {
        Json::Undefined => Value::String(UNDEF.into()),
        Json::Null => Value::Null,
        Json::Bool(b) => Value::Bool(*b),
        Json::Num(x) => enc(*x),
        Json::Str(s) => Value::String(s.clone()),
        Json::Arr(a) => Value::Array(a.iter().map(enc_json).collect()),
        Json::Obj(o) => Value::Object(o.iter().map(|(k, v)| (k.clone(), enc_json(v))).collect()),
    }
}

fn axes_summary(ax: &PlotAxes) -> Value {
    let a = ax.axes.as_axes();
    let flags: Map<String, Value> = axes_flags(&ax.axes).iter().map(|(k, v)| (k.clone(), enc_json(v))).collect();
    json!({
        "type": axes_type_name(&ax.axes),
        "name": ax.name,
        "flags": flags,
        "cal": calibration_points_of(&ax.axes).iter().map(enc_json).collect::<Vec<_>>(),
        "metadata": Value::Object(a.get_metadata()),
        "calibrated": a.is_calibrated(),
        "probes": PROBES.iter().map(|&(x, y)| a.pixel_to_data(x, y).into_iter().map(enc).collect::<Vec<_>>()).collect::<Vec<_>>(),
    })
}

fn binding<T: PartialEq + Copy>(b: Binding<T>, ids: &[T]) -> Value {
    match b {
        None => Value::String(UNDEF.into()),
        Some(None) => Value::Null,
        Some(Some(id)) => json!(ids.iter().position(|i| *i == id).map_or(-1, |p| p as i64)),
    }
}

/// A number as `JSON.parse(JSON.stringify(x))` gives it: non-finite as null.
fn json_num(x: f64) -> Value {
    if x.is_finite() { enc(x) } else { Value::Null }
}

fn doc_summary(pd: &PlotData, doc: &ReadDocument) -> Value {
    let axes: Vec<AxesId> = pd.get_axes_coll().iter().map(|(i, _)| *i).collect();
    let dss: Vec<DatasetId> = pd.get_datasets().iter().map(|(i, _)| *i).collect();
    let mss: Vec<MeasurementId> = pd.get_measurement_coll().iter().map(|(i, _)| *i).collect();
    let member = |m: &Member| match m {
        Member::Axes(id) => json!(["axes", axes.iter().position(|i| i == id).map_or(-1, |p| p as i64)]),
        Member::Dataset(id) => json!(["dataset", dss.iter().position(|i| i == id).map_or(-1, |p| p as i64)]),
        Member::Measurement(id) => json!(["measurement", mss.iter().position(|i| i == id).map_or(-1, |p| p as i64)]),
    };
    let group = |g: &ReadGroup| {
        let mut o = Map::new();
        for (name, lists) in [("axes", &g.axes), ("datasets", &g.datasets), ("measurements", &g.measurements)] {
            if let Some(lists) = lists {
                o.insert(name.into(), Value::Object(lists.iter().map(|(k, v)| (k.clone(), v.iter().map(member).collect())).collect()));
            }
        }
        Value::Object(o)
    };
    let mut out = Map::new();
    if let Some(f) = &doc.file {
        out.insert("file".into(), group(f));
    }
    if let Some(p) = &doc.page {
        out.insert("page".into(), group(p));
    }
    if let Some(m) = &doc.misc {
        out.insert("misc".into(), m.clone());
    }
    Value::Object(out)
}

fn summarize(pd: &PlotData, result: &DeserializeResult) -> Value {
    let axes: Vec<AxesId> = pd.get_axes_coll().iter().map(|(i, _)| *i).collect();
    let cats: Vec<CategoryAxisId> = pd.get_category_axis_coll().iter().map(|(i, _)| *i).collect();
    let channel = |c: Channel| match c {
        Channel::Value(x) => enc(x),
        Channel::Null => Value::Null,
        Channel::Undefined => Value::String(UNDEF.into()),
    };
    json!({
        "result": match result {
            DeserializeResult::Failed => json!(false),
            DeserializeResult::Version3 => json!(true),
            DeserializeResult::Version4(doc) => doc_summary(pd, doc),
        },
        "axes": pd.get_axes_coll().iter().map(|(_, a)| axes_summary(a)).collect::<Vec<_>>(),
        "datasets": pd.get_datasets().iter().map(|(id, ds)| json!({
            "name": ds.name,
            "color": ds.color_rgb.serialize().into_iter().map(channel).collect::<Vec<_>>(),
            "keys": ds.get_metadata_keys(),
            "pixels": ds.get_all_pixels().iter().map(|p| json!({
                "x": enc(p.x), "y": enc(p.y),
                "metadata": match &p.metadata {
                    PixelMetadata::Absent => Value::String(UNDEF.into()),
                    PixelMetadata::Null => Value::Null,
                    PixelMetadata::Map(m) => Value::Object(m.clone()),
                },
            })).collect::<Vec<_>>(),
            "slots": ds.get_slot_names(),
            "tuples": ds.get_all_tuples().iter().map(|t| match t {
                None => Value::Null,
                Some(t) => Value::Array(t.iter().map(|s| s.map_or(Value::Null, |v| json!(v))).collect()),
            }).collect::<Vec<_>>(),
            "metadata": Value::Object(ds.get_metadata()),
            "axes": binding(pd.get_axes_for_dataset(*id), &axes),
            "category": binding(pd.get_category_axis_for_dataset(*id), &cats),
            "auto": pd.get_auto_detection_data_for_dataset(*id).cloned().unwrap_or(Value::String(UNDEF.into())),
        })).collect::<Vec<_>>(),
        "measurements": pd.get_measurement_coll().iter().map(|(id, m)| json!({
            "kind": match measurement_kind(m) { MeasurementKind::Distance => "Distance", MeasurementKind::Angle => "Angle", MeasurementKind::Area => "Area" },
            "data": (0..m.connection_count() as i64).map(|i| m.get_connection_at(i).unwrap().iter().map(|&x| json_num(x)).collect::<Vec<_>>()).collect::<Vec<_>>(),
            "axes": binding(pd.get_axes_for_measurement(*id), &axes),
        })).collect::<Vec<_>>(),
        "categoryAxes": pd.get_category_axis_coll().iter().map(|(_, c)| json!({
            "name": c.name,
            "categories": c.get_categories(),
            "edges": c.get_axis_edges().map_or(Value::Null, |e| json!([{ "x": enc(e[0].x), "y": enc(e[0].y) }, { "x": enc(e[1].x), "y": enc(e[1].y) }])),
            "convention": c.get_convention().as_str(),
            "clicked": c.get_clicked().as_str(),
            "ticks": c.get_tick_params().iter().map(|&t| enc(t)).collect::<Vec<_>>(),
            "adjusted": c.has_adjustments(),
            "countDeclared": c.has_declared_count(),
            "marked": c.categories_marked(),
        })).collect::<Vec<_>>(),
        "heatmap": pd.get_heatmap_layer().map_or(Value::Null, |h| enc_json(&h.to_json())),
        "regions": pd.get_not_data_regions().iter().map(|r| enc_json(&r.to_json())).collect::<Vec<_>>(),
        "area": pd.get_data_area().map_or(Value::Null, |a| enc_json(&a.to_json())),
    })
}

/// Whether serde_json keeps object keys in insertion order (its `preserve_order` feature).
fn maps_keep_order() -> bool {
    let v: Value = serde_json::from_str(r#"{"b":1,"a":2}"#).unwrap();
    v.as_object().unwrap().keys().next().map(String::as_str) == Some("b")
}

thread_local! {
    static TEXTS: Cell<usize> = const { Cell::new(0) };
    static NUMBER_ONLY: Cell<usize> = const { Cell::new(0) };
    static ORDER_ONLY: Cell<usize> = const { Cell::new(0) };
}

/// A JSON text as tokens: numbers as values, everything else (strings with their quotes, punctuation, literals)
/// as the exact text.
#[derive(Debug, PartialEq)]
enum Token {
    Num(f64),
    Text(String),
}

fn tokens(s: &str) -> Vec<Token> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == b'"' {
            let start = i;
            i += 1;
            while b[i] != b'"' {
                i += if b[i] == b'\\' { 2 } else { 1 };
            }
            i += 1;
            out.push(Token::Text(s[start..i].to_string()));
        } else if c == b'-' || c.is_ascii_digit() {
            let start = i;
            while i < b.len() && matches!(b[i], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9') {
                i += 1;
            }
            out.push(Token::Num(s[start..i].parse().unwrap()));
        } else if c.is_ascii_alphabetic() {
            let start = i;
            while i < b.len() && b[i].is_ascii_alphabetic() {
                i += 1;
            }
            out.push(Token::Text(s[start..i].to_string()));
        } else {
            out.push(Token::Text((c as char).to_string()));
            i += 1;
        }
    }
    out
}

/// The written text against the TypeScript's. Byte for byte is the expectation; two departures are accepted and
/// counted, each for a stated reason:
///
/// * a number differing in its last digits (within 1e-9 relative) with every other token identical: the `value`
///   each point carries is `pixel_to_data`, which the axes ports reproduce to 1e-9, not to the bit;
/// * keys in a different order inside objects that came from a parsed file (metadata, autoDetectionData, misc):
///   without serde_json's `preserve_order` feature its maps sort their keys, so the order they were read in is
///   gone. With the feature on, this allowance is never used.
fn text_value(expected: &Value, actual: String) -> Value {
    TEXTS.with(|n| n.set(n.get() + 1));
    let Some(e) = expected.as_str() else { return Value::String(actual) };
    if e == actual {
        return Value::String(actual);
    }
    let (te, ta) = (tokens(e), tokens(&actual));
    let close = |a: &Token, b: &Token| match (a, b) {
        (Token::Num(x), Token::Num(y)) => (x - y).abs() <= 1e-9 * x.abs().max(y.abs()).max(1.0),
        _ => a == b,
    };
    if te.len() == ta.len() && te.iter().zip(&ta).all(|(a, b)| close(a, b)) {
        NUMBER_ONLY.with(|n| n.set(n.get() + 1));
        return expected.clone();
    }
    if !maps_keep_order() {
        let (a, b): (Value, Value) = (serde_json::from_str(e).unwrap(), serde_json::from_str(&actual).unwrap());
        if diff(&a, &b, 1e-9, "").is_none() {
            ORDER_ONLY.with(|n| n.set(n.get() + 1));
            return expected.clone();
        }
    }
    if std::env::var("PT_DEBUG").is_ok() {
        let at = e.bytes().zip(actual.bytes()).position(|(a, b)| a != b).unwrap_or(e.len().min(actual.len()));
        let lo = at.saturating_sub(150);
        eprintln!("TEXT DIFF at {at}:\n  ts: {}\n  rs: {}", &e[lo..(at + 80).min(e.len())], &actual[lo..(at + 80).min(actual.len())]);
    }
    Value::String(actual)
}

fn read_and_write(project: &Value, clock: &Clock, expected: &Value) -> Value {
    let mut pd = PlotData::new();
    let result = pd.deserialize(project, clock);
    let text = pd.serialize(None).stringify();
    let first = json!({ "model": summarize(&pd, &result), "text": text_value(&expected["first"]["text"], text.clone()) });
    let mut again = PlotData::new();
    let reread: Value = serde_json::from_str(&text).unwrap();
    let result2 = again.deserialize(&reread, clock);
    let text2 = again.serialize(None).stringify();
    json!({ "first": first, "again": { "model": summarize(&again, &result2), "text": text_value(&expected["again"]["text"], text2) } })
}

fn idx(v: &Value) -> usize {
    v.as_u64().unwrap() as usize
}

fn edit(c: &Case, clock: &Clock) -> Value {
    let mut pd = PlotData::new();
    pd.deserialize(&c.input["project"], clock);
    for op in c.input["ops"].as_array().unwrap() {
        let axes: Vec<AxesId> = pd.get_axes_coll().iter().map(|(i, _)| *i).collect();
        let dss: Vec<DatasetId> = pd.get_datasets().iter().map(|(i, _)| *i).collect();
        let mss: Vec<MeasurementId> = pd.get_measurement_coll().iter().map(|(i, _)| *i).collect();
        let cats: Vec<CategoryAxisId> = pd.get_category_axis_coll().iter().map(|(i, _)| *i).collect();
        let opt = |v: &Value, ids: &[AxesId]| if v.is_null() { None } else { Some(ids[idx(v)]) };
        match op[0].as_str().unwrap() {
            "deleteAxes" => pd.delete_axes(axes[idx(&op[1])]),
            "deleteDataset" => pd.delete_dataset(dss[idx(&op[1])]),
            "deleteMeasurement" => pd.delete_measurement(mss[idx(&op[1])]),
            "deleteCategoryAxis" => pd.delete_category_axis(cats[idx(&op[1])]),
            "setAxesForDataset" => pd.set_axes_for_dataset(dss[idx(&op[1])], opt(&op[2], &axes)),
            "setAxesForMeasurement" => pd.set_axes_for_measurement(mss[idx(&op[1])], opt(&op[2], &axes)),
            "setCategoryAxisForDataset" => {
                let c = if op[2].is_null() { None } else { Some(cats[idx(&op[2])]) };
                pd.set_category_axis_for_dataset(dss[idx(&op[1])], c)
            }
            "addMeasurement" => {
                let mut m = match op[1].as_str().unwrap() {
                    "Distance" => ConnectedPoints::distance(),
                    "Angle" => ConnectedPoints::angle(),
                    _ => ConnectedPoints::area(),
                };
                for conn in op[2].as_array().unwrap() {
                    m.add_connection(conn.as_array().unwrap().iter().map(num).collect());
                }
                pd.add_measurement(m, op[3].as_bool().unwrap());
            }
            "addAxes" => {
                if let Ok(Some(ax)) = axes_from_entry(&op[1], clock) {
                    pd.add_axes(ax);
                }
            }
            "setAutoDetection" => pd.set_auto_detection_data_for_dataset(dss[idx(&op[1])], op[2].clone()),
            "setHeatmapLayer" => pd.set_heatmap_layer(read_heatmap_layer(Some(&op[1]))),
            "setLayers" => {
                pd.set_not_data_regions(&read_not_data_regions(Some(&op[1])));
                pd.set_data_area(read_data_area(Some(&op[2])));
            }
            "renameAxes" => pd.axes_mut(axes[idx(&op[1])]).unwrap().name = op[2].as_str().unwrap().to_string(),
            other => panic!("unknown op {other}"),
        }
    }
    let doc = match c.input.get("doc") {
        None => None,
        Some(Value::String(s)) if s == UNDEF => None,
        Some(d) => Some(d),
    };
    let text = pd.serialize(doc).stringify();
    json!({ "model": summarize(&pd, &DeserializeResult::Version3), "text": text_value(&c.output["text"], text) })
}

#[test]
fn matches_the_typescript() {
    replay("plot_data", 1e-9, |c| {
        let clock = Clock::new(num(&c.input["now"]), &Utc);
        match c.fn_name.as_str() {
            "read" => Some(read_and_write(&c.input["project"], &clock, &c.output)),
            "edit" => Some(edit(c, &clock)),
            _ => None,
        }
    });
    let (texts, numbers, order) = (TEXTS.with(Cell::get), NUMBER_ONLY.with(Cell::get), ORDER_ONLY.with(Cell::get));
    eprintln!(
        "plot_data: {texts} written texts: {} byte for byte, {numbers} differing only in the last digits of a number, {order} only in the key order of parsed objects",
        texts - numbers - order
    );
}
