//! Rust port of `engine/contourLabel.ts`: what a contour line's inline label SAID, kept in the series' own
//! metadata as the evidence for its level, and never exported as a data point.
//!
//! A read is offered, not asserted: too many reads were wrong to write them into the Level field unasked, and a
//! wrong level looks exactly like a right one.

use plottracer_core::model::dataset::Dataset;
use serde_json::{json, Value};

#[derive(Debug, Clone, PartialEq)]
pub struct LabelRead {
    /// What the reader made of the label, tidied.
    pub text: String,
    /// The number it reads as, or None when the read was refused.
    pub value: Option<f64>,
    /// Why it was refused, or None.
    pub refused: Option<String>,
    /// Where the label sits, image pixels.
    pub at: [f64; 2],
}

const KEY: &str = "contourLabelRead";

/// The read `dataset` carries, or None, also for anything a file holds that is not that exact shape. A present
/// key must be present in full: an absent `value` or `refused` is refused, as the TypeScript's `!== null` reads it.
pub fn get_label_read(dataset: &Dataset) -> Option<LabelRead> {
    let meta = dataset.get_metadata();
    let raw = meta.get(KEY)?.as_object()?;
    let text = raw.get("text")?.as_str()?.to_string();
    let value = match raw.get("value")? {
        Value::Null => None,
        Value::Number(n) => Some(n.as_f64()?),
        _ => return None,
    };
    let refused = match raw.get("refused")? {
        Value::Null => None,
        Value::String(s) => Some(s.clone()),
        _ => return None,
    };
    let at = raw.get("at")?.as_array()?;
    if at.len() != 2 {
        return None;
    }
    let (x, y) = (at[0].as_f64()?, at[1].as_f64()?);
    Some(LabelRead { text, value, refused, at: [x, y] })
}

/// Store (or, with None, clear) the read. A non-finite number is written as JSON writes it, null.
pub fn set_label_read(dataset: &mut Dataset, read: Option<&LabelRead>) {
    let mut meta = dataset.get_metadata();
    match read {
        Some(r) => {
            let value = r.value.map(Value::from).unwrap_or(Value::Null);
            let refused = r.refused.clone().map(Value::String).unwrap_or(Value::Null);
            meta.insert(
                KEY.into(),
                json!({ "text": r.text, "value": value, "refused": refused, "at": [Value::from(r.at[0]), Value::from(r.at[1])] }),
            );
        }
        None => {
            meta.remove(KEY);
        }
    }
    dataset.set_metadata(meta);
}
