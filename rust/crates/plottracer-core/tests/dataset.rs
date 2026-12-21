mod common;
use common::*;
use plottracer_core::model::color::Channel;
use plottracer_core::model::dataset::*;
use serde_json::{json, Map, Value};

fn undef() -> Value {
    Value::String("__undefined__".into())
}

fn int(v: &Value) -> i64 {
    v.as_i64().unwrap_or_else(|| panic!("not an integer: {v}"))
}

fn metadata(v: Option<&Value>) -> PixelMetadata {
    match v {
        None => PixelMetadata::Absent,
        Some(Value::String(s)) if s == "__undefined__" => PixelMetadata::Absent,
        Some(Value::Null) => PixelMetadata::Null,
        Some(Value::Object(m)) => PixelMetadata::Map(m.clone()),
        Some(other) => panic!("metadata: {other}"),
    }
}

fn enc_metadata(m: &PixelMetadata) -> Value {
    match m {
        PixelMetadata::Absent => undef(),
        PixelMetadata::Null => Value::Null,
        PixelMetadata::Map(m) => Value::Object(m.clone()),
    }
}

fn enc_point(p: &PixelPoint) -> Value {
    json!({ "x": enc(p.x), "y": enc(p.y), "metadata": enc_metadata(&p.metadata) })
}

fn enc_slot(s: &Option<i64>) -> Value {
    s.map_or(Value::Null, |v| json!(v))
}

fn enc_tuple(t: &Tuple) -> Value {
    Value::Array(t.iter().map(enc_slot).collect())
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect()
}

/// A radius as the TypeScript received it: absent or null take the default, text goes through parseFloat.
fn threshold(v: Option<&Value>) -> Option<f64> {
    match v {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if s == "__undefined__" => None,
        Some(Value::String(s)) if s == "NaN" || s == "Infinity" || s == "-Infinity" => Some(num(&Value::String(s.clone()))),
        Some(Value::String(s)) => Some(js_parse_float(s)),
        Some(n) => Some(num(n)),
    }
}

fn state(d: &Dataset) -> Value {
    json!({
        "count": d.get_count(),
        "hasMetadata": d.has_metadata(),
        "points": d.get_all_pixels().iter().map(enc_point).collect::<Vec<_>>(),
        "tuples": d.get_all_tuples().iter().map(|t| t.as_ref().map_or(Value::Null, enc_tuple)).collect::<Vec<_>>(),
        "tupleCount": d.get_tuple_count(),
        "slotNames": d.get_slot_names(),
        "hasSlots": d.has_slots(),
        "pointGroupsCount": d.get_point_groups_count(),
        "metadataKeys": d.get_metadata_keys(),
        "seriesMetadata": Value::Object(d.get_metadata()),
    })
}

fn unit(r: Result<(), DatasetError>) -> Value {
    match r {
        Ok(()) => undef(),
        Err(e) => json!({ "__throws__": e.to_string() }),
    }
}

fn apply(d: &mut Dataset, op: &str, a: &[Value]) -> Value {
    match op {
        "addPixel" => json!(d.add_pixel(num(&a[0]), num(&a[1]), metadata(a.get(2)))),
        "insertPixel" => {
            d.insert_pixel(int(&a[0]), num(&a[1]), num(&a[2]), metadata(a.get(3)));
            undef()
        }
        "getPixel" => d.get_pixel(int(&a[0])).map_or(undef(), enc_point),
        "setPixelAt" => {
            d.set_pixel_at(int(&a[0]), num(&a[1]), num(&a[2]));
            undef()
        }
        "setMetadataAt" => {
            d.set_metadata_at(int(&a[0]), metadata(a.get(1)));
            undef()
        }
        "removePixelAtIndex" => {
            d.remove_pixel_at_index(int(&a[0]));
            undef()
        }
        "removeLastPixel" => json!(d.remove_last_pixel()),
        "findNearestPixel" => json!(d.find_nearest_pixel(num(&a[0]), num(&a[1]), threshold(a.get(2)))),
        "removeNearestPixel" => json!(d.remove_nearest_pixel(num(&a[0]), num(&a[1]), threshold(a.get(2)))),
        "clearAll" => {
            d.clear_all();
            undef()
        }
        "reorderPixels" => {
            let order: Vec<i64> = a[0].as_array().unwrap().iter().map(int).collect();
            json!(d.reorder_pixels(&order))
        }
        "setSlotNames" => {
            d.set_slot_names(strings(&a[0]));
            undef()
        }
        "adoptSlots" => {
            d.adopt_slots(strings(&a[0]));
            undef()
        }
        "getSlotIndexInTuple" => json!(d.get_slot_index_in_tuple(int(&a[0]), int(&a[1]))),
        "getPixelIndexesInGroup" => Value::Array(d.get_pixel_indexes_in_group(int(&a[0])).iter().map(enc_slot).collect()),
        "removeSlotFromTuples" => {
            d.remove_slot_from_tuples(int(&a[0]));
            undef()
        }
        "addTuple" => d.add_tuple(int(&a[0])).map_or(Value::Null, |i| json!(i)),
        "addEmptyTupleAt" => {
            d.add_empty_tuple_at(int(&a[0]));
            undef()
        }
        "addToTupleAt" => unit(d.add_to_tuple_at(int(&a[0]), int(&a[1]), int(&a[2]))),
        "swapTupleSlots" => {
            d.swap_tuple_slots(int(&a[0]), int(&a[1]), int(&a[2]));
            undef()
        }
        "removeTuple" => {
            d.remove_tuple(int(&a[0]));
            undef()
        }
        "removeFromTupleAt" => unit(d.remove_from_tuple_at(int(&a[0]), int(&a[1]))),
        "getTupleIndex" => match d.get_tuple_index(int(&a[0])) {
            Ok(i) => json!(i),
            Err(e) => json!({ "__throws__": e.to_string() }),
        },
        "getTuple" => d.get_tuple(int(&a[0])).map_or(undef(), enc_tuple),
        "getTupleCount" => json!(d.get_tuple_count()),
        "isTupleEmpty" => match d.is_tuple_empty(int(&a[0])) {
            Ok(b) => json!(b),
            Err(e) => json!({ "__throws__": e.to_string() }),
        },
        "refreshTuplesAfterGroupAdd" => {
            d.refresh_tuples_after_group_add(int(&a[0]) as usize);
            undef()
        }
        "refreshTuplesAfterPixelRemoval" => {
            d.refresh_tuples_after_pixel_removal(int(&a[0]));
            undef()
        }
        "setMetadataKeys" => {
            d.set_metadata_keys(strings(&a[0]));
            undef()
        }
        "setMetadata" => {
            let m: Map<String, Value> = a[0].as_object().unwrap().clone();
            d.set_metadata(m);
            undef()
        }
        other => panic!("unknown op {other}"),
    }
}

/// The TypeScript's own throw messages stay; for the hole in the tuple list it throws a TypeError whose text is
/// V8's, so there only the fact of the throw is compared.
fn normalize(expected: &Value, actual: Value) -> Value {
    let exp_msg = expected.get("__throws__").and_then(|m| m.as_str());
    let act_msg = actual.get("__throws__").and_then(|m| m.as_str());
    match (exp_msg, act_msg) {
        (Some(e), Some(a)) if !e.starts_with("Dataset:") && a == DatasetError::HoleInTuples.to_string() => expected.clone(),
        _ => actual,
    }
}

#[test]
fn matches_the_typescript() {
    // Coordinates are echoed, never computed: 5e-16 only absorbs serde_json's default float parse (one ulp).
    replay("dataset", 5e-16, |c| {
        if c.fn_name != "sequence" {
            return None;
        }
        let expected = c.output.as_array().unwrap();
        let mut d = Dataset::default();
        let color: Vec<Value> = d.color_rgb.serialize().iter().map(|ch| match ch {
            Channel::Value(x) => enc(*x),
            _ => Value::Null,
        }).collect();
        let mut steps = vec![json!({
            "ret": undef(), "state": state(&d), "name": d.name, "variableNames": d.variable_names, "color": color,
        })];
        for (i, o) in c.input.as_array().unwrap().iter().enumerate() {
            let ret = apply(&mut d, o["op"].as_str().unwrap(), o["args"].as_array().unwrap());
            let ret = normalize(&expected[i + 1]["ret"], ret);
            steps.push(json!({ "ret": ret, "state": state(&d) }));
        }
        Some(Value::Array(steps))
    });
}

#[test]
fn parse_float_reads_a_prefix() {
    assert_eq!(js_parse_float(" 12.5px"), 12.5);
    assert_eq!(js_parse_float("-.5e1x"), -5.0);
    assert_eq!(js_parse_float("5."), 5.0);
    assert_eq!(js_parse_float("1e"), 1.0);
    assert_eq!(js_parse_float("-Infinityz"), f64::NEG_INFINITY);
    assert!(js_parse_float(".").is_nan());
    assert!(js_parse_float("abc").is_nan());
    assert!(js_parse_float("\u{0085}1").is_nan());
    assert_eq!(js_parse_float("\u{FEFF}7"), 7.0);
}
