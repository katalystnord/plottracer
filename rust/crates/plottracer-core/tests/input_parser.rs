mod common;
use common::*;
use plottracer_core::model::calibration::CalValue;
use plottracer_core::model::date_conversion::{Clock, Utc};
use plottracer_core::model::input_parser::*;
use serde_json::{json, Value};

/// An input as the generator wrote it: `{ "num": x }` for a number, a string, or null / "__undefined__".
fn input(v: &Value) -> Option<CalValue> {
    match v {
        Value::Null => None,
        Value::String(s) if s == "__undefined__" => None,
        Value::String(s) => Some(CalValue::Str(s.clone())),
        Value::Object(o) => Some(CalValue::Num(num(&o["num"]))),
        other => panic!("not an input: {other}"),
    }
}

#[test]
fn matches_the_typescript() {
    let parser = std::cell::RefCell::new(InputParser::new());
    replay("input_parser", 0.0, |c| {
        if c.fn_name != "parse" {
            return None;
        }
        let mut p = parser.borrow_mut();
        let clock = Clock::new(num(&c.input["now"]), &Utc);
        let result = match p.parse(input(&c.input["input"]).as_ref(), &clock) {
            None => Value::Null,
            Some(Parsed::Number(x)) => enc(x),
            Some(Parsed::Numbers(xs)) => Value::Array(xs.into_iter().map(enc).collect()),
            Some(Parsed::Dates(ds)) => json!(ds),
        };
        Some(json!({
            "result": result,
            "isValid": p.is_valid,
            "isDate": p.is_date,
            "formatting": p.formatting,
            "isArray": p.is_array,
        }))
    });
}
