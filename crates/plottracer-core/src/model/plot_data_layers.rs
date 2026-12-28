//! Rust port of `core/plotDataLayers.ts`: load-time checks for the per-figure layers of a project file (the
//! heatmap record, the not-data regions and the data area). A malformed piece is dropped rather than half-read,
//! so a damaged file opens with what is sound.
//!
//! Some fields accept anything that converts to a finite number (`Number(v)`: null reads as 0, `"0.5"` as 0.5);
//! others accept only real numbers. Which rule applies where is the TypeScript's, kept as it is.

use super::plot_data_format::{
    js_string, js_to_number, real_finite, AxisStamp, AxisStampKey, HeatmapGridRecord, HeatmapLabelsRecord,
    HeatmapLayer, KeyBubble, NotDataRegion, PixelPair, Rect,
};
use serde_json::Value;

/// `typeof v === 'object' && v !== null`: arrays count, and their properties are their indexes.
fn is_object(v: Option<&Value>) -> bool {
    matches!(v, Some(Value::Object(_)) | Some(Value::Array(_)))
}

/// `v[key]` on something `is_object` accepted.
fn field<'a>(v: Option<&'a Value>, key: &str) -> Option<&'a Value> {
    match v {
        Some(Value::Object(m)) => m.get(key),
        Some(Value::Array(a)) => key.parse::<usize>().ok().filter(|i| i.to_string() == key).and_then(|i| a.get(i)),
        _ => None,
    }
}

/// At least two dividers, every one converting to a finite number.
fn divider_list(v: Option<&Value>) -> Option<Vec<f64>> {
    let Some(Value::Array(a)) = v else { return None };
    let out: Vec<f64> = a.iter().map(|x| js_to_number(Some(x))).collect();
    if out.len() < 2 || !out.iter().all(|x| x.is_finite()) {
        return None;
    }
    Some(out)
}

fn pixel_pair(v: Option<&Value>) -> Option<PixelPair> {
    if !is_object(v) {
        return None;
    }
    Some(PixelPair { px: real_finite(field(v, "px"))?, py: real_finite(field(v, "py"))? })
}

fn two_pixel_pairs(v: Option<&Value>) -> Option<[PixelPair; 2]> {
    let Some(Value::Array(a)) = v else { return None };
    if a.len() != 2 {
        return None;
    }
    Some([pixel_pair(a.first())?, pixel_pair(a.get(1))?])
}

fn axis_stamp(v: Option<&Value>) -> Option<AxisStamp> {
    if !is_object(v) {
        return None;
    }
    let x = two_pixel_pairs(field(v, "x"))?;
    let y = two_pixel_pairs(field(v, "y"))?;
    let mut stamp = AxisStamp { x, y, key: None };
    // `'key' in v`: an array has no such property.
    let has_key = matches!(v, Some(Value::Object(m)) if m.contains_key("key"));
    if has_key {
        let key = field(v, "key");
        if !is_object(key) {
            return None;
        }
        let Some(Value::Array(at)) = field(key, "at") else { return None };
        if at.is_empty() {
            return None;
        }
        let points: Option<Vec<PixelPair>> = at.iter().map(|p| pixel_pair(Some(p))).collect();
        let points = points?;
        let Some(Value::Array(values)) = field(key, "values") else { return None };
        let values: Option<Vec<String>> = values.iter().map(|s| s.as_str().map(str::to_string)).collect();
        let values = values?;
        let Some(Value::Bool(log)) = field(key, "log") else { return None };
        stamp.key = Some(AxisStampKey { at: points, values, log: *log });
    }
    Some(stamp)
}

/// `/^\d+,\d+$/` (ASCII digits only, as JavaScript's `\d`).
fn reading_key(cell: &str) -> bool {
    let Some((a, b)) = cell.split_once(',') else { return false };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    digits(a) && digits(b)
}

/// The heatmap record, or None when nothing in it is usable. Readings outside 0 to 1 are dropped, never clamped:
/// a clamped value would claim a reading nobody took. A bad axis stamp is dropped without costing the grid, since
/// the stamp only tells whether the axes moved since the grid was made.
pub fn read_heatmap_layer(raw: Option<&Value>) -> Option<HeatmapLayer> {
    if !is_object(raw) {
        return None;
    }
    let mut layer = HeatmapLayer::default();

    let grid = field(raw, "grid");
    if is_object(grid) {
        if let (Some(x), Some(y)) = (divider_list(field(grid, "x")), divider_list(field(grid, "y"))) {
            layer.grid = Some(HeatmapGridRecord { x, y, axis_at: axis_stamp(field(grid, "axisAt")) });
        }
    }

    let labels = field(raw, "labels");
    if is_object(labels) {
        if let (Some(Value::Array(x)), Some(Value::Array(y))) = (field(labels, "x"), field(labels, "y")) {
            layer.labels = Some(HeatmapLabelsRecord {
                x: x.iter().map(|v| js_string(Some(v))).collect(),
                y: y.iter().map(|v| js_string(Some(v))).collect(),
            });
        }
    }

    let readings = field(raw, "readings");
    if is_object(readings) {
        let entries: Vec<(String, &Value)> = match readings {
            Some(Value::Object(m)) => super::plot_data_format::js_key_order(m.keys()).into_iter().map(|k| (k.clone(), &m[k])).collect(),
            Some(Value::Array(a)) => a.iter().enumerate().map(|(i, v)| (i.to_string(), v)).collect(),
            _ => Vec::new(),
        };
        let mut kept = Vec::new();
        for (cell, value) in entries {
            let n = js_to_number(Some(value));
            if reading_key(&cell) && n.is_finite() && (0.0..=1.0).contains(&n) {
                kept.push((cell, n));
            }
        }
        if !kept.is_empty() {
            layer.readings = Some(kept);
        }
    }

    if let Some(Value::Array(edges)) = field(raw, "keyEdges") {
        let pair = |e: &Value| {
            let [t, v] = e.as_array()?.as_slice() else { return None };
            let (t, v) = (t.as_f64()?, v.as_f64()?);
            ((0.0..=1.0).contains(&t) && v.is_finite()).then_some((t, v))
        };
        let kept: Vec<(f64, f64)> = edges.iter().filter_map(pair).collect();
        layer.key_edges = (!kept.is_empty()).then_some(kept);
    }

    (layer.key_edges.is_some() || layer.grid.is_some() || layer.labels.is_some() || layer.readings.is_some()).then_some(layer)
}

pub fn read_not_data_regions(raw: Option<&Value>) -> Vec<NotDataRegion> {
    let Some(Value::Array(items)) = raw else { return Vec::new() };
    let mut out = Vec::new();
    for item in items {
        let item = Some(item);
        if !is_object(item) {
            continue;
        }
        let x = js_to_number(field(item, "x"));
        let y = js_to_number(field(item, "y"));
        let width = js_to_number(field(item, "width"));
        let height = js_to_number(field(item, "height"));
        if ![x, y, width, height].iter().all(|v| v.is_finite()) || width <= 0.0 || height <= 0.0 {
            continue;
        }
        let legend = matches!(field(item, "kind"), Some(Value::String(s)) if s == "legend");
        out.push(NotDataRegion { x, y, width, height, legend });
    }
    out
}

/// A size key: only bubbles with a place and a width.
pub fn read_size_key(raw: Option<&Value>) -> Vec<KeyBubble> {
    let Some(Value::Array(items)) = raw else { return Vec::new() };
    let one = |i: &Value| {
        let i = Some(i);
        let n = |k: &str| real_finite(field(i, k));
        Some(KeyBubble { x: n("x")?, y: n("y")?, diameter: n("diameter").filter(|d| *d > 0.0)?, value: n("value") })
    };
    items.iter().filter_map(one).collect()
}

/// The names along the X axis and the Y axis: an entry that is no text names nothing.
pub fn read_axis_names(raw: Option<&Value>) -> [Vec<String>; 2] {
    ["x", "y"].map(|k| match field(raw, k) {
        Some(Value::Array(names)) => names.iter().map(|n| n.as_str().unwrap_or_default().to_string()).collect(),
        _ => Vec::new(),
    })
}

pub fn read_data_area(raw: Option<&Value>) -> Option<Rect> {
    if !is_object(raw) {
        return None;
    }
    let x = real_finite(field(raw, "x"))?;
    let y = real_finite(field(raw, "y"))?;
    let width = real_finite(field(raw, "width"))?;
    let height = real_finite(field(raw, "height"))?;
    if width <= 0.0 || height <= 0.0 {
        return None;
    }
    Some(Rect { x, y, width, height })
}

/// A detached copy of a region, exactly as given (no checks on set).
pub fn copy_region(r: &NotDataRegion) -> NotDataRegion {
    *r
}
