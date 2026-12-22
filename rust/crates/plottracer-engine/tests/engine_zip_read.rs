mod common;
use common::*;
use plottracer_engine::base64::{base64_to_bytes, bytes_to_base64};
use plottracer_engine::zip_read::*;
use serde_json::{json, Map, Value};

fn outcome<T>(r: Result<T, ZipError>, ok: impl FnOnce(T) -> Value) -> Value {
    match r {
        Ok(v) => json!({ "ok": ok(v) }),
        Err(e) => json!({ "error": { "name": e.name(), "message": e.message() } }),
    }
}

#[test]
fn matches_the_typescript() {
    replay("engine_zip_read", 0.0, |c| {
        let archive = || base64_to_bytes(c.input["archive"].as_str().unwrap()).unwrap();
        Some(match c.fn_name.as_str() {
            "MAX_TOTAL_UNCOMPRESSED" => enc(MAX_TOTAL_UNCOMPRESSED),
            "unzipBounded" => {
                let max = c.input["maxTotal"].as_f64().unwrap_or(MAX_TOTAL_UNCOMPRESSED);
                outcome(unzip_bounded(&archive(), max), |files| {
                    Value::Object(files.into_iter().map(|(k, v)| (k, Value::String(bytes_to_base64(&v)))).collect::<Map<_, _>>())
                })
            }
            "unzipEntry" => {
                let max = c.input["maxSize"].as_f64().unwrap_or(DEFAULT_ENTRY_MAX);
                outcome(unzip_entry(&archive(), c.input["name"].as_str().unwrap(), max), |d| match d {
                    Some(d) => Value::String(bytes_to_base64(&d)),
                    None => Value::String("__undefined__".into()),
                })
            }
            _ => return None,
        })
    });
}
