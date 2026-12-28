//! Rust port of `core/plotDataFormat.ts`: the shapes of a project file's plot data, what
//! [`PlotData::serialize`](super::plot_data::PlotData::serialize) writes and
//! [`PlotData::deserialize`](super::plot_data::PlotData::deserialize) reads.
//!
//! The TypeScript module is types only. A project file is read loosely (a damaged field is a fact about the file,
//! not a reason to refuse it), so the readers take a `serde_json::Value` and apply JavaScript's own coercions, which
//! live here: [`js_string`], [`js_to_number`], [`js_truthy`] and property access that tells a primitive (no such
//! property) from null (a TypeError, which fails the read).
//!
//! The writer builds a [`Json`]: an ordered JSON tree whose objects keep their keys in the order JavaScript would
//! enumerate them (integer-like keys first, ascending, then the rest in insertion order), and whose
//! [`Json::stringify`] is `JSON.stringify` to the byte: JavaScript's number text, `null` for NaN and the
//! infinities, an absent value dropped from an object and `null` in an array.

use super::color::js_number_string;
use super::math_functions::js;
use serde_json::{Map, Value};

/// An ordered JSON value, as a JavaScript object graph holds it before `JSON.stringify`.
#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    /// `undefined`: dropped from an object, `null` in an array.
    Undefined,
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    /// Keys in enumeration order; [`Json::set`] keeps a replaced key where it was, as JavaScript does.
    Obj(Vec<(String, Json)>),
}

/// A canonical array index (`0`, `17`, below 2^32 - 1): JavaScript enumerates such keys first, ascending.
fn array_index(key: &str) -> Option<u32> {
    if key.is_empty() || (key.len() > 1 && key.starts_with('0')) || !key.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    key.parse::<u64>().ok().filter(|&n| n < u32::MAX as u64).map(|n| n as u32)
}

/// Keys of a JSON object in JavaScript's enumeration order, given them in insertion order.
pub fn js_key_order<'a>(keys: impl Iterator<Item = &'a String>) -> Vec<&'a String> {
    let mut indexed: Vec<(u32, &String)> = Vec::new();
    let mut named = Vec::new();
    for k in keys {
        match array_index(k) {
            Some(n) => indexed.push((n, k)),
            None => named.push(k),
        }
    }
    indexed.sort_by_key(|(n, _)| *n);
    indexed.into_iter().map(|(_, k)| k).chain(named).collect()
}

impl Json {
    pub fn obj() -> Json {
        Json::Obj(Vec::new())
    }

    /// `target[key] = value`: a new key is placed in enumeration order, an existing one keeps its place.
    pub fn set(&mut self, key: &str, value: Json) {
        let Json::Obj(entries) = self else { panic!("Json::set on a non-object") };
        if let Some(e) = entries.iter_mut().find(|(k, _)| k == key) {
            e.1 = value;
            return;
        }
        match array_index(key) {
            Some(n) => {
                let at = entries.iter().position(|(k, _)| array_index(k).is_none_or(|m| m > n)).unwrap_or(entries.len());
                entries.insert(at, (key.to_string(), value));
            }
            None => entries.push((key.to_string(), value)),
        }
    }

    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// A parsed JSON value, with its object keys in JavaScript's enumeration order. serde_json gives them in its
    /// map's order: insertion order with its `preserve_order` feature, sorted without it.
    pub fn from_value(v: &Value) -> Json {
        match v {
            Value::Null => Json::Null,
            Value::Bool(b) => Json::Bool(*b),
            Value::Number(n) => Json::Num(n.as_f64().unwrap_or(f64::NAN)),
            Value::String(s) => Json::Str(s.clone()),
            Value::Array(a) => Json::Arr(a.iter().map(Json::from_value).collect()),
            Value::Object(m) => {
                Json::Obj(js_key_order(m.keys()).into_iter().map(|k| (k.clone(), Json::from_value(&m[k]))).collect())
            }
        }
    }

    pub fn from_map(m: &Map<String, Value>) -> Json {
        Json::Obj(js_key_order(m.keys()).into_iter().map(|k| (k.clone(), Json::from_value(&m[k]))).collect())
    }

    pub fn nums(xs: &[f64]) -> Json {
        Json::Arr(xs.iter().map(|&x| Json::Num(x)).collect())
    }

    pub fn strs(xs: &[String]) -> Json {
        Json::Arr(xs.iter().map(|s| Json::Str(s.clone())).collect())
    }

    /// `JSON.stringify(this)` with no indentation.
    pub fn stringify(&self) -> String {
        let mut out = String::new();
        self.write(&mut out);
        out
    }

    fn write(&self, out: &mut String) {
        match self {
            Json::Undefined | Json::Null => out.push_str("null"),
            Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Json::Num(x) => {
                if x.is_finite() {
                    out.push_str(&js_number_string(*x));
                } else {
                    out.push_str("null");
                }
            }
            Json::Str(s) => quote(s, out),
            Json::Arr(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    item.write(out);
                }
                out.push(']');
            }
            Json::Obj(entries) => {
                out.push('{');
                let mut first = true;
                for (k, v) in entries {
                    if matches!(v, Json::Undefined) {
                        continue;
                    }
                    if !first {
                        out.push(',');
                    }
                    first = false;
                    quote(k, out);
                    out.push(':');
                    v.write(out);
                }
                out.push('}');
            }
        }
    }

    /// The value as `JSON.parse(JSON.stringify(this))` would give it (undefined dropped or nulled, non-finite
    /// numbers as null), as a serde_json value.
    pub fn to_value(&self) -> Value {
        match self {
            Json::Undefined | Json::Null => Value::Null,
            Json::Bool(b) => Value::Bool(*b),
            Json::Num(x) => serde_json::Number::from_f64(if *x == 0.0 { 0.0 } else { *x }).map_or(Value::Null, Value::Number),
            Json::Str(s) => Value::String(s.clone()),
            Json::Arr(items) => Value::Array(items.iter().map(Json::to_value).collect()),
            Json::Obj(entries) => Value::Object(
                entries.iter().filter(|(_, v)| !matches!(v, Json::Undefined)).map(|(k, v)| (k.clone(), v.to_value())).collect(),
            ),
        }
    }
}

/// A JSON string literal as `JSON.stringify` writes it: `"` and `\` escaped, the C0 controls as `\b \t \n \f \r`
/// or `\u00xx` (lowercase hex), everything else as is.
fn quote(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// A read fails where the TypeScript would throw (reading a property of null or undefined, iterating something
/// that is not iterable, a required list that is missing); `deserialize` reports it as `false`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadError;

/// `v[key]` as JavaScript reads it: a property of an object, nothing on any other primitive or on a missing value
/// (`None` is undefined), and a TypeError on null.
pub fn prop<'a>(v: Option<&'a Value>, key: &str) -> Result<Option<&'a Value>, ReadError> {
    match v {
        None | Some(Value::Null) => Err(ReadError),
        Some(Value::Object(m)) => Ok(m.get(key)),
        Some(Value::Array(a)) => Ok(array_index(key).and_then(|i| a.get(i as usize))),
        Some(_) => Ok(None),
    }
}

/// `v?.[key]`: as [`prop`], but null and undefined give undefined.
pub fn prop_opt<'a>(v: Option<&'a Value>, key: &str) -> Option<&'a Value> {
    match v {
        None | Some(Value::Null) => None,
        other => prop(other, key).ok().flatten(),
    }
}

/// Undefined or null.
pub fn missing(v: Option<&Value>) -> bool {
    matches!(v, None | Some(Value::Null))
}

/// The items `for (const x of v)` visits: an array's elements, a string's code points; anything else throws.
pub fn iterate(v: Option<&Value>) -> Result<Vec<Value>, ReadError> {
    match v {
        Some(Value::Array(a)) => Ok(a.clone()),
        Some(Value::String(s)) => Ok(s.chars().map(|c| Value::String(c.to_string())).collect()),
        _ => Err(ReadError),
    }
}

/// `v ?? []` then iterated.
pub fn iterate_or_empty(v: Option<&Value>) -> Result<Vec<Value>, ReadError> {
    if missing(v) {
        Ok(Vec::new())
    } else {
        iterate(v)
    }
}

/// `Boolean(v)`.
pub fn js_truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// `String(v)`; `None` is undefined.
pub fn js_string(v: Option<&Value>) -> String {
    match v {
        None => "undefined".into(),
        Some(Value::Null) => "null".into(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Number(n)) => js_number_string(n.as_f64().unwrap_or(f64::NAN)),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(a)) => {
            a.iter().map(|x| if missing(Some(x)) { String::new() } else { js_string(Some(x)) }).collect::<Vec<_>>().join(",")
        }
        Some(Value::Object(_)) => "[object Object]".into(),
    }
}

/// `Number(v)`; `None` is undefined.
pub fn js_to_number(v: Option<&Value>) -> f64 {
    match v {
        None => f64::NAN,
        Some(Value::Null) => 0.0,
        Some(Value::Bool(b)) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => js::string_to_number(s),
        Some(Value::Array(_)) => js::string_to_number(&js_string(v)),
        Some(Value::Object(_)) => f64::NAN,
    }
}

/// A real number that is finite (`typeof v === 'number' && Number.isFinite(v)`); text and null do not qualify.
pub fn real_finite(v: Option<&Value>) -> Option<f64> {
    match v {
        Some(Value::Number(n)) => n.as_f64().filter(|x| x.is_finite()),
        _ => None,
    }
}

/// `Number.isInteger(v)`.
pub fn js_integer(v: Option<&Value>) -> Option<f64> {
    real_finite(v).filter(|x| x.fract() == 0.0)
}

/// `parseInt(text, 10)`: leading whitespace, a sign, then the decimal digits that follow; NaN when there are none.
pub fn js_parse_int(text: &str) -> f64 {
    let t = text.trim_start_matches(js::is_space);
    let (sign, rest) = match t.as_bytes().first() {
        Some(b'-') => (-1.0, &t[1..]),
        Some(b'+') => (1.0, &t[1..]),
        _ => (1.0, t),
    };
    let digits: &str = &rest[..rest.bytes().take_while(|b| b.is_ascii_digit()).count()];
    if digits.is_empty() {
        return f64::NAN;
    }
    sign * digits.parse::<f64>().unwrap_or(f64::NAN)
}

/// A pixel position in a heatmap stamp.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PixelPair {
    pub px: f64,
    pub py: f64,
}

/// Where the heatmap's color key was placed, recorded with the grid.
#[derive(Debug, Clone, PartialEq)]
pub struct AxisStampKey {
    pub at: Vec<PixelPair>,
    pub values: Vec<String>,
    pub log: bool,
}

/// Where the heatmap's axes were when its grid was made, so a later move of the axes can be noticed.
#[derive(Debug, Clone, PartialEq)]
pub struct AxisStamp {
    pub x: [PixelPair; 2],
    pub y: [PixelPair; 2],
    pub key: Option<AxisStampKey>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HeatmapGridRecord {
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub axis_at: Option<AxisStamp>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HeatmapLabelsRecord {
    pub x: Vec<String>,
    pub y: Vec<String>,
}

/// The heatmap record of a project: the grid's dividers, the row and column labels, and each cell's position on
/// the color key (0 to 1), keyed `"column,row"` in the order read.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct HeatmapLayer {
    pub grid: Option<HeatmapGridRecord>,
    pub labels: Option<HeatmapLabelsRecord>,
    pub readings: Option<Vec<(String, f64)>>,
    /// The values typed for the edges of a banded key's bands: (where along the key 0..1, the value).
    pub key_edges: Option<Vec<(f64, f64)>>,
}

/// A bubble of a bubble chart's size key: its middle and width on the picture, and the number printed beside it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KeyBubble {
    pub x: f64,
    pub y: f64,
    pub diameter: f64,
    pub value: Option<f64>,
}

impl KeyBubble {
    pub fn to_json(&self) -> Json {
        let mut o = Json::obj();
        o.set("x", Json::Num(self.x));
        o.set("y", Json::Num(self.y));
        o.set("diameter", Json::Num(self.diameter));
        if let Some(v) = self.value {
            o.set("value", Json::Num(v));
        }
        o
    }
}

/// A region of the figure that holds no data (a legend, say).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NotDataRegion {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// `kind: "legend"`, the only kind there is.
    pub legend: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

fn pair_json(p: &PixelPair) -> Json {
    Json::Obj(vec![("px".into(), Json::Num(p.px)), ("py".into(), Json::Num(p.py))])
}

impl AxisStamp {
    pub fn to_json(&self) -> Json {
        let mut o = Json::Obj(vec![
            ("x".into(), Json::Arr(self.x.iter().map(pair_json).collect())),
            ("y".into(), Json::Arr(self.y.iter().map(pair_json).collect())),
        ]);
        if let Some(k) = &self.key {
            o.set(
                "key",
                Json::Obj(vec![
                    ("at".into(), Json::Arr(k.at.iter().map(pair_json).collect())),
                    ("values".into(), Json::strs(&k.values)),
                    ("log".into(), Json::Bool(k.log)),
                ]),
            );
        }
        o
    }
}

impl HeatmapLayer {
    pub fn to_json(&self) -> Json {
        let mut o = Json::obj();
        if let Some(g) = &self.grid {
            let mut grid = Json::Obj(vec![("x".into(), Json::nums(&g.x)), ("y".into(), Json::nums(&g.y))]);
            if let Some(s) = &g.axis_at {
                grid.set("axisAt", s.to_json());
            }
            o.set("grid", grid);
        }
        if let Some(l) = &self.labels {
            o.set("labels", Json::Obj(vec![("x".into(), Json::strs(&l.x)), ("y".into(), Json::strs(&l.y))]));
        }
        if let Some(r) = &self.readings {
            let mut readings = Json::obj();
            for (k, v) in r {
                readings.set(k, Json::Num(*v));
            }
            o.set("readings", readings);
        }
        if let Some(e) = &self.key_edges {
            o.set("keyEdges", Json::Arr(e.iter().map(|(t, v)| Json::nums(&[*t, *v])).collect()));
        }
        o
    }
}

impl NotDataRegion {
    pub fn to_json(&self) -> Json {
        let mut o = Rect { x: self.x, y: self.y, width: self.width, height: self.height }.to_json();
        if self.legend {
            o.set("kind", Json::Str("legend".into()));
        }
        o
    }
}

impl Rect {
    pub fn to_json(&self) -> Json {
        Json::Obj(vec![
            ("x".into(), Json::Num(self.x)),
            ("y".into(), Json::Num(self.y)),
            ("width".into(), Json::Num(self.width)),
            ("height".into(), Json::Num(self.height)),
        ])
    }
}
