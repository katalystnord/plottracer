//! Replaying golden vectors written by `rust/golden/gen/*.gen.ts`.
#![allow(dead_code)]

use serde_json::Value;
use std::path::PathBuf;

pub struct Case {
    pub fn_name: String,
    pub input: Value,
    pub output: Value,
}

pub fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The cases of golden/data/<name>.json.
pub fn load(name: &str) -> Vec<Case> {
    let path = repo_root().join(format!("golden/data/{name}.json"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let v: Value = serde_json::from_str(&text).unwrap();
    v["cases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| Case { fn_name: c["fn"].as_str().unwrap().to_string(), input: c["input"].clone(), output: c["output"].clone() })
        .collect()
}

/// A number as the generator encoded it: a JSON number, or "NaN" / "Infinity" / "-Infinity".
pub fn num(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap(),
        Value::String(s) if s == "NaN" => f64::NAN,
        Value::String(s) if s == "Infinity" => f64::INFINITY,
        Value::String(s) if s == "-Infinity" => f64::NEG_INFINITY,
        other => panic!("not a number: {other}"),
    }
}

/// Encode an f64 the way the generator does, so outputs compare as JSON.
pub fn enc(x: f64) -> Value {
    if x.is_nan() {
        Value::String("NaN".into())
    } else if x == f64::INFINITY {
        Value::String("Infinity".into())
    } else if x == f64::NEG_INFINITY {
        Value::String("-Infinity".into())
    } else {
        serde_json::Number::from_f64(x).map(Value::Number).unwrap()
    }
}

/// Exact on Linux where a test asks for that. Elsewhere `powf` is another library's, a last bit off, which a curve fit makes more
/// of: six digits have to be the same.
fn close(a: f64, b: f64, rel: f64) -> bool {
    let rel = if cfg!(target_os = "linux") { rel } else { rel.max(1e-6) };
    if a.is_nan() && b.is_nan() {
        return true;
    }
    if a == b {
        return true;
    }
    (a - b).abs() <= rel * 1f64.max(a.abs()).max(b.abs())
}

/// Compares two encoded values: numbers within `rel` relative tolerance (NaN equals NaN), everything else exactly.
/// Returns the path of the first difference.
pub fn diff(expected: &Value, actual: &Value, rel: f64, at: &str) -> Option<String> {
    let as_num = |v: &Value| -> Option<f64> {
        match v {
            Value::Number(n) => n.as_f64(),
            Value::String(s) if s == "NaN" || s == "Infinity" || s == "-Infinity" => Some(num(v)),
            _ => None,
        }
    };
    if let (Some(a), Some(b)) = (as_num(expected), as_num(actual)) {
        return if close(a, b, rel) { None } else { Some(format!("{at}: expected {a}, got {b}")) };
    }
    // numbers written out inside a text, as the project file's `meta` holds them, are numbers there too
    if let (Value::String(a), Value::String(b), false) = (expected, actual, cfg!(target_os = "linux")) {
        if let (Ok(a @ Value::Object(_)), Ok(b @ Value::Object(_))) = (serde_json::from_str::<Value>(a), serde_json::from_str::<Value>(b)) {
            return diff(&a, &b, rel, at);
        }
    }
    match (expected, actual) {
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                return Some(format!("{at}: expected {} items, got {}", a.len(), b.len()));
            }
            a.iter().zip(b).enumerate().find_map(|(i, (x, y))| diff(x, y, rel, &format!("{at}[{i}]")))
        }
        (Value::Object(a), Value::Object(b)) => {
            for (k, x) in a {
                match b.get(k) {
                    Some(y) => {
                        if let Some(d) = diff(x, y, rel, &format!("{at}.{k}")) {
                            return Some(d);
                        }
                    }
                    None => return Some(format!("{at}.{k}: missing")),
                }
            }
            b.keys().find(|k| !a.contains_key(*k)).map(|k| format!("{at}.{k}: unexpected"))
        }
        _ if expected == actual => None,
        _ => Some(format!("{at}: expected {expected}, got {actual}")),
    }
}

/// Where the slices of a tilted pie meet is asked since 3.8. Left at 0 it changes no answer, and is taken out before what
/// the TypeScript answered is compared; anything else in it stays, and would show.
#[allow(dead_code)]
pub fn without_meets(mut v: Value) -> Value {
    match &mut v {
        Value::Object(m) => {
            if m.get("meets") == Some(&Value::from("0")) {
                m.remove("meets");
            }
            m.values_mut().for_each(|x| *x = without_meets(x.take()));
        }
        Value::Array(a) => {
            a.retain(|x| x["key"] != "meets");
            a.iter_mut().for_each(|x| *x = without_meets(x.take()));
        }
        _ => {}
    }
    v
}

/// Runs every case of `name` through `run`; panics listing the first failures. `run` returns None for a case whose
/// `fn` it does not handle, which also fails, so no case is skipped silently.
pub fn replay(name: &str, rel: f64, run: impl Fn(&Case) -> Option<Value>) {
    let cases = load(name);
    assert!(!cases.is_empty(), "{name}: no cases");
    let mut failures = Vec::new();
    for (i, c) in cases.iter().enumerate() {
        match run(c) {
            None => failures.push(format!("case {i} ({}): not handled", c.fn_name)),
            Some(actual) => {
                if let Some(d) = diff(&c.output, &without_meets(actual), rel, "") {
                    failures.push(format!("case {i} ({}): {d}\n  input: {}", c.fn_name, truncate(&c.input.to_string())));
                }
            }
        }
    }
    if !failures.is_empty() {
        let n = failures.len();
        failures.truncate(10);
        panic!("{name}: {n} of {} cases differ:\n{}", cases.len(), failures.join("\n"));
    }
}

fn truncate(s: &str) -> String {
    // cut at a character boundary: a byte cut inside a multi-byte character would panic and hide the difference
    match s.char_indices().nth(300) { Some((i, _)) => format!("{}...", &s[..i]), None => s.to_string() }
}

/// RGBA pixels of a PNG under the repository, as the app's ImageData holds them.
pub struct Image {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

pub fn read_png(rel: &str) -> Image {
    let path = repo_root().join(rel);
    let decoder = png::Decoder::new(std::fs::File::open(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())));
    let mut decoder = decoder;
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).unwrap();
    let (w, h) = (info.width as usize, info.height as usize);
    let src = &buf[..info.buffer_size()];
    let data = match info.color_type {
        png::ColorType::Rgba => src.to_vec(),
        png::ColorType::Rgb => src.chunks(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        png::ColorType::GrayscaleAlpha => src.chunks(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
        png::ColorType::Grayscale => src.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => unreachable!("EXPAND turns palette images into RGB(A)"),
    };
    Image { width: w, height: h, data }
}

/// The options of a broken axis are new in 3.6: an answer of ours without them, where none is ticked, to compare with one
/// recorded before. One that is ticked stays, and differs.
#[allow(dead_code)]
pub fn without_breaks(v: &mut Value) {
    let new = |k: &str| matches!(k, "isBroken" | "isBrokenX" | "isBrokenY");
    match v {
        Value::Object(m) => {
            m.retain(|k, v| !(new(k) && v == "false"));
            m.values_mut().for_each(without_breaks);
        }
        Value::Array(a) => {
            a.retain(|o| !o["key"].as_str().is_some_and(new));
            a.iter_mut().for_each(without_breaks);
        }
        _ => {}
    }
}
