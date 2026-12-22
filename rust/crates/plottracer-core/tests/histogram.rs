mod common;
use common::*;
use plottracer_core::algorithms::histogram::*;
use serde_json::{json, Value};

fn corner(v: &Value) -> Option<BinCorner> {
    if v.is_null() { None } else { Some(BinCorner { x: num(&v["x"]), y: num(&v["y"]) }) }
}

fn enc_bin(b: &HistogramBin) -> Value {
    let mut o = json!({ "binStart": enc(b.bin_start), "binEnd": enc(b.bin_end), "value": enc(b.value) });
    if let Some(e) = b.value_err {
        o["valueErr"] = enc(e);
    }
    o
}

#[test]
fn matches_the_typescript() {
    replay("histogram", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "binFromCorners" => enc_bin(&bin_from_corners(corner(&i[0]).unwrap(), corner(&i[1]).unwrap())),
            "binsFromCorners" => {
                let tuples: Vec<Vec<Option<BinCorner>>> =
                    i[0].as_array().unwrap().iter().map(|t| t.as_array().unwrap().iter().map(corner).collect()).collect();
                Value::Array(bins_from_corners(&tuples).iter().map(|b| b.as_ref().map(enc_bin).unwrap_or(Value::Null)).collect())
            }
            _ => return None,
        })
    });
}
