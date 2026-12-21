mod common;
use common::*;
use plottracer_core::model::color::*;
use serde_json::{json, Value};

fn channel(v: &Value) -> Channel {
    match v {
        Value::Null => Channel::Null,
        Value::String(s) if s == "__undefined__" => Channel::Undefined,
        other => Channel::Value(js_num(other)),
    }
}

/// A number the generator wrote as JavaScript's text, parsed exactly (serde_json's default parser may be an ulp off).
fn js_num(v: &Value) -> f64 {
    v.as_str().unwrap().parse().unwrap()
}

fn enc_channel(c: &Channel) -> Value {
    match c {
        Channel::Value(x) => enc(*x),
        Channel::Null => Value::Null,
        Channel::Undefined => Value::String("__undefined__".into()),
    }
}

/// The TypeScript constructor with fewer than four arguments: the missing ones are undefined.
fn construct(args: &Value) -> Color {
    let mut given = [Channel::Undefined; 4];
    for (i, a) in args.as_array().unwrap().iter().enumerate() {
        given[i] = channel(a);
    }
    Color::from_channels(given)
}

fn state(c: &Color) -> Value {
    json!({
        "rgb": c.to_rgb_string(),
        "rgba": c.to_rgba_string(),
        "serialize": c.serialize().iter().map(enc_channel).collect::<Vec<_>>(),
        "getRGB": c.get_rgb().iter().map(enc_channel).collect::<Vec<_>>(),
    })
}

#[test]
fn matches_the_typescript() {
    // Number TEXT is compared exactly, as strings. Numeric outputs are echoes of stored channels, so they would be
    // exact too, but serde_json's default float parser reads an expected value up to one ulp off: 5e-16 allows that.
    replay("color", 5e-16, |c| {
        Some(match c.fn_name.as_str() {
            "construct" => state(&construct(&c.input)),
            "constructThenDeserialize" => {
                let mut col = construct(&c.input["args"]);
                let data: Vec<Channel> = c.input["data"].as_array().unwrap().iter().map(channel).collect();
                col.deserialize(&data);
                state(&col)
            }
            "String" => Value::String(js_number_string(js_num(&c.input[0]))),
            _ => return None,
        })
    });
}

#[test]
fn default_is_opaque_black() {
    assert_eq!(Color::default().to_rgba_string(), "rgba(0, 0, 0, 255)");
}
