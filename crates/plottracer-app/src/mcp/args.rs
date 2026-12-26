//! What an agent sends, read with nothing taken for granted.

use crate::mcp::state::Region;
use plottracer_core::model::math_functions::js;
use serde_json::{Map, Value};

/// A tool's arguments; anything that is no object counts as none.
pub struct Args(Map<String, Value>);

impl Args {
    pub fn new(v: Value) -> Args {
        Args(if let Value::Object(m) = v { m } else { Map::new() })
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.0.get(key)
    }

    pub fn text(&self, key: &str) -> Option<&str> {
        self.get(key)?.as_str()
    }

    pub fn number(&self, key: &str) -> Option<f64> {
        number(self.get(key))
    }

    pub fn region(&self, key: &str) -> Option<Region> {
        read_region(self.get(key)?)
    }

    pub fn xy(&self, key: &str) -> Option<(f64, f64)> {
        read_xy(self.get(key)?)
    }

    pub fn is_true(&self, key: &str) -> bool {
        self.get(key) == Some(&Value::Bool(true))
    }
}

pub fn number(v: Option<&Value>) -> Option<f64> {
    v?.as_f64().filter(|n| n.is_finite())
}

pub fn read_xy(v: &Value) -> Option<(f64, f64)> {
    Some((number(v.get("x"))?, number(v.get("y"))?))
}

pub fn read_region(v: &Value) -> Option<Region> {
    let n = |k| number(v.get(k));
    Some(Region { x: n("x")?, y: n("y")?, width: n("width")?, height: n("height")? }).filter(|r| r.width > 0.0 && r.height > 0.0)
}

/// A value as JavaScript writes it into a sentence.
pub fn as_text(v: Option<&Value>) -> String {
    match v {
        None => "undefined".into(),
        Some(Value::Null) => "null".into(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Number(n)) => js::number_to_string(n.as_f64().unwrap_or(f64::NAN)),
        Some(Value::Array(a)) => a.iter().map(|v| if v.is_null() { String::new() } else { as_text(Some(v)) }).collect::<Vec<_>>().join(","),
        Some(Value::Object(_)) => "[object Object]".into(),
    }
}
