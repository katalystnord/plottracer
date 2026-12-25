//! Replays rust/golden/data/engine_heatmap_run.json: the heatmap run on seeded inputs and on the repository's heatmap
//! figures (the color-bar fixtures and the sample heatmaps): the key and its refusals, the frame, the stamp, the
//! readings, the grid's handles, detection and the read matrix. Exact.

mod common;

use common::{enc, load, num, read_png, replay, Case};
use plottracer_core::algorithms::axis_ticks::Point2D;
use plottracer_core::algorithms::color_scale::ColorScale;
use plottracer_core::algorithms::heatmap_read::PixelProjector;
use plottracer_core::model::axes::xy::XYAxes;
use plottracer_core::model::banded_axis::CategoryAxisPoint;
use plottracer_core::model::calibration::{CalValue, Calibration};
use plottracer_core::model::date_conversion::EPOCH_UTC;
use plottracer_core::model::export_precision::PixelReadableAxes;
use plottracer_core::model::plot_data_format::{AxisStamp, AxisStampKey, PixelPair};
use plottracer_engine::canvas_overlays::PlacedCalibPoint;
use plottracer_engine::heatmap_run::*;
use serde_json::{json, Value};
use std::collections::HashMap;

enum Proj {
    Xy(XYAxes),
    Affine([f64; 6], bool),
}

impl Proj {
    fn of(s: &Value) -> Proj {
        if s["kind"] == "xy" {
            let mut cal = Calibration::new(None);
            for p in s["calib"].as_array().unwrap() {
                let st = |k: usize| Some(CalValue::Str(p[k].as_str().unwrap().to_string()));
                cal.add_point(num(&p[0]), num(&p[1]), st(2), st(3), None);
            }
            let mut axes = XYAxes::new();
            axes.calibrate(&cal, s["logX"].as_bool().unwrap(), s["logY"].as_bool().unwrap(), s["noRotation"].as_bool().unwrap(), &EPOCH_UTC);
            return Proj::Xy(axes);
        }
        let m: Vec<f64> = s["m"].as_array().unwrap().iter().map(num).collect();
        Proj::Affine([m[0], m[1], m[2], m[3], m[4], m[5]], s["inverse"].as_bool().unwrap())
    }
    fn to_px(&self, x: f64, y: f64) -> Point2D {
        match self {
            Proj::Xy(a) => {
                let (px, py) = a.data_to_pixel(x, y);
                Point2D { x: px, y: py }
            }
            Proj::Affine([a, b, c, d, e, f], _) => Point2D { x: a + b * x + c * y, y: d + e * x + f * y },
        }
    }
    fn to_data(&self, px: f64, py: f64) -> Option<Vec<f64>> {
        match self {
            Proj::Xy(a) => Some(a.pixel_to_data(px, py)),
            Proj::Affine(_, false) => None,
            Proj::Affine([a, b, c, d, e, f], true) => {
                let det = b * f - c * e;
                Some(vec![(f * (px - a) - c * (py - d)) / det, (-e * (px - a) + b * (py - d)) / det])
            }
        }
    }
}

impl PixelProjector for Proj {
    fn data_to_pixel(&self, x: f64, y: f64) -> Point2D {
        self.to_px(x, y)
    }
    fn pixel_to_data(&self, x: f64, y: f64) -> Option<Vec<f64>> {
        self.to_data(x, y)
    }
}

/// The same projector, forward only (the unit tests' synthetic `{ dataToPixel }`).
struct ForwardOnly<'a>(&'a Proj);
impl PixelProjector for ForwardOnly<'_> {
    fn data_to_pixel(&self, x: f64, y: f64) -> Point2D {
        self.0.to_px(x, y)
    }
}

/// The frame's projector: always the way in, the way out only when the case says so.
struct Frame<'a>(&'a Proj, bool);
impl DataProjector for Frame<'_> {
    fn pixel_to_data(&self, px: f64, py: f64) -> Vec<f64> {
        self.0.to_data(px, py).unwrap()
    }
    fn data_to_pixel(&self, x: f64, y: f64) -> Option<Point2D> {
        if self.1 {
            Some(self.0.to_px(x, y))
        } else {
            None
        }
    }
}

fn arr(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(num).collect()
}
fn earr(v: &[f64]) -> Value {
    Value::Array(v.iter().map(|&x| enc(x)).collect())
}
fn pj(p: &Point2D) -> Value {
    json!({"x": enc(p.x), "y": enc(p.y)})
}
fn cpj(p: &CategoryAxisPoint) -> Value {
    json!({"x": enc(p.x), "y": enc(p.y)})
}
fn grid(v: &Value) -> HeatmapState {
    HeatmapState { x_dividers: arr(&v["xDividers"]), y_dividers: arr(&v["yDividers"]) }
}
fn gj(g: &HeatmapState) -> Value {
    json!({"xDividers": earr(&g.x_dividers), "yDividers": earr(&g.y_dividers)})
}
fn placed(v: &Value) -> Placed {
    v.as_object()
        .unwrap()
        .iter()
        .map(|(k, p)| (k.clone(), PlacedCalibPoint { px: num(&p["px"]), py: num(&p["py"]), values: p["values"].as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect() }))
        .collect()
}
fn options(v: &Value) -> Option<HashMap<String, String>> {
    v.as_object().map(|o| o.iter().map(|(k, x)| (k.clone(), x.as_str().unwrap().to_string())).collect())
}
fn readings(v: &Value) -> HeatmapCellReadings {
    v.as_array().unwrap().iter().map(|p| (p[0].as_str().unwrap().to_string(), num(&p[1]))).collect()
}
fn rj(r: &HeatmapCellReadings) -> Value {
    Value::Array(r.iter().map(|(k, t)| json!([k, enc(*t)])).collect())
}
fn pair(p: &PixelPair) -> Value {
    json!({"px": enc(p.px), "py": enc(p.py)})
}
fn stamp_json(s: &AxisStamp) -> Value {
    let mut o = json!({"x": [pair(&s.x[0]), pair(&s.x[1])], "y": [pair(&s.y[0]), pair(&s.y[1])]});
    if let Some(k) = &s.key {
        o["key"] = json!({"at": k.at.iter().map(pair).collect::<Vec<_>>(), "values": k.values, "log": k.log});
    }
    o
}
fn stamp_of(v: &Value) -> Option<AxisStamp> {
    if v.is_null() {
        return None;
    }
    let pp = |p: &Value| PixelPair { px: num(&p["px"]), py: num(&p["py"]) };
    let key = v.get("key").map(|k| AxisStampKey {
        at: k["at"].as_array().unwrap().iter().map(pp).collect(),
        values: k["values"].as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect(),
        log: k["log"].as_bool().unwrap(),
    });
    Some(AxisStamp { x: [pp(&v["x"][0]), pp(&v["x"][1])], y: [pp(&v["y"][0]), pp(&v["y"][1])], key })
}
fn scale_json(s: &ColorScale) -> Value {
    json!({
        "strip": {
            "samples": s.strip.samples.iter().map(|x| json!({"t": enc(x.t), "rgb": earr(&x.rgb), "noise": enc(x.noise)})).collect::<Vec<_>>(),
            "from": pj(&s.strip.from), "to": pj(&s.strip.to), "thickness": enc(s.strip.thickness),
        },
        "ticks": s.ticks.iter().map(|t| json!({"point": pj(&t.point), "value": enc(t.value)})).collect::<Vec<_>>(),
        "log": s.log,
    })
}
fn kind(s: &str) -> AxisKind {
    if s == "category" {
        AxisKind::Category
    } else {
        AxisKind::Value
    }
}
fn labels(v: &Value) -> HeatmapLabels {
    let l = |a: &Value| a.as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect();
    HeatmapLabels { x: l(&v["x"]), y: l(&v["y"]) }
}
fn row_json(r: &HeatmapRow) -> Value {
    let mut o = json!({
        "col": r.col, "row": r.row, "xMin": enc(r.x_min), "xMax": enc(r.x_max), "yMin": enc(r.y_min), "yMax": enc(r.y_max),
        "xCentre": enc(r.x_centre), "yCentre": enc(r.y_centre), "value": r.value.map_or(Value::Null, enc),
        "keyPosition": r.key_position.map_or(Value::Null, enc), "source": r.source.as_str(), "uniformity": enc(r.uniformity),
        "warning": r.warning, "xLabel": r.x_label, "yLabel": r.y_label, "xIsCategory": r.x_is_category, "yIsCategory": r.y_is_category,
    });
    if let Some(c) = &r.rgb {
        o["rgb"] = earr(c);
    }
    if let Some(c) = &r.key_rgb {
        o["keyRgb"] = earr(c);
    }
    o
}
fn image_of(file: &str) -> (Vec<u8>, usize, usize) {
    let im = read_png(file);
    (im.data, im.width, im.height)
}
fn opt_num(v: &Value) -> Option<f64> {
    if v.is_null() || v == "__undefined__" {
        None
    } else {
        Some(num(v))
    }
}

/// The scales the generator kept (`scales` there), rebuilt in the same order: [0] is the first, [1] the first log one.
fn kept_scales() -> Vec<(bool, ColorScale)> {
    let mut out = Vec::new();
    for c in load("engine_heatmap_run") {
        if c.fn_name != "buildColorScale" || c.output["scale"].is_null() || c.output["scale"] == "ok" {
            continue;
        }
        let (data, w, h) = image_of(c.input["image"]["file"].as_str().unwrap());
        let log = c.input["log"].as_bool().unwrap();
        let s = build_color_scale(&placed(&c.input["placed"]), &SourceImage { data: &data, width: w, height: h }, log).unwrap();
        out.push((log, s));
    }
    out
}

fn run(c: &Case, scales: &[(bool, ColorScale)]) -> Option<Value> {
    let i = &c.input;
    Some(match c.fn_name.as_str() {
        "checksum" => {
            let im = read_png(i["file"].as_str().unwrap());
            let mut sum = 0i64;
            for (k, &v) in im.data.iter().enumerate() {
                sum = (sum + v as i64 * ((k % 251) as i64 + 1)) % 2147483647;
            }
            json!({"width": im.width, "height": im.height, "sum": sum})
        }
        "buildColorScale" => {
            let (data, w, h) = image_of(i["image"]["file"].as_str().unwrap());
            let res = build_color_scale(&placed(&i["placed"]), &SourceImage { data: &data, width: w, height: h }, i["log"].as_bool().unwrap());
            let full = matches!(i["variant"].as_str(), Some("clean") | Some("other-log"));
            match res {
                Ok(s) if full => json!({"scale": scale_json(&s), "error": null}),
                Ok(_) => json!({"scale": "ok", "error": null}),
                Err(e) => json!({"scale": null, "error": e}),
            }
        }
        "keySpanFromClicks" => {
            let pc = |v: &Value| PlacedCalibPoint { px: num(&v["px"]), py: num(&v["py"]), values: v["values"].as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect() };
            key_span_from_clicks(&pc(&i["k1"]), &pc(&i["k2"]), &pc(&i["kv1"]), &pc(&i["kv2"]), i["log"].as_bool().unwrap()).map_or(Value::Null, |k| {
                json!({"from": enc(k.from), "to": enc(k.to), "halfStep": enc(k.half_step), "strip": {"from": pj(&k.strip.0), "to": pj(&k.strip.1), "thickness": enc(k.strip.2)}})
            })
        }
        "heatmapAxisKinds" | "heatmapBounds" | "heatmapBandCounts" => {
            let cal = if i["hasCal"].as_bool().unwrap() {
                let mut cal = Calibration::new(Some(3));
                for p in i["pts"].as_array().unwrap() {
                    let v = |x: &Value| match x {
                        Value::String(s) if s == "__undefined__" => None,
                        Value::String(s) => Some(CalValue::Str(s.clone())),
                        Value::Number(_) => Some(CalValue::Num(num(x))),
                        _ => None,
                    };
                    cal.add_point(num(&p[0]), num(&p[1]), v(&p[2]), v(&p[3]), v(&p[4]));
                }
                Some(cal)
            } else {
                None
            };
            let m = &i["meta"];
            let s = |k: &str| m[k].as_str().map(str::to_string);
            let meta = HeatmapMeta { x_kind: s("heatmapXKind"), y_kind: s("heatmapYKind"), x_ticks: s("heatmapXTicks"), y_ticks: s("heatmapYTicks") };
            let carrier = HeatmapFrameCarrier { calibration: cal.as_ref(), meta: &meta };
            match c.fn_name.as_str() {
                "heatmapAxisKinds" => {
                    let k = heatmap_axis_kinds(&carrier);
                    json!({"x": k.x.as_str(), "y": k.y.as_str()})
                }
                "heatmapBounds" => heatmap_bounds(&carrier).map_or(Value::Null, |(a, b, c, d)| json!({"xMin": enc(a), "xMax": enc(b), "yMin": enc(c), "yMax": enc(d)})),
                _ => {
                    let (a, b) = heatmap_band_counts(&carrier);
                    json!({"columns": enc(a), "rows": enc(b)})
                }
            }
        }
        "initialGridFor" | "initialGrid" => {
            let b = &i["bounds"];
            let bounds = (num(&b["xMin"]), num(&b["xMax"]), num(&b["yMin"]), num(&b["yMax"]));
            if c.fn_name == "initialGrid" {
                gj(&initial_grid(bounds))
            } else {
                gj(&initial_grid_for(bounds, (num(&i["counts"]["columns"]), num(&i["counts"]["rows"]))))
            }
        }
        "labelOrderReversed" => {
            let (x, y) = label_order_reversed(&grid(&i["grid"]), &Proj::of(&i["proj"]));
            json!({"x": x, "y": y})
        }
        "labelsForCells" => match labels_for_cells(&labels(&i["labels"]), &grid(&i["grid"]), &Proj::of(&i["proj"])) {
            Some(l) => json!({"x": l.x, "y": l.y}),
            None if c.output.get("__throws__").is_some() => c.output.clone(),
            None => Value::Null,
        },
        "heatmapAxisOverlays" => {
            let (x, y) = heatmap_axis_overlays(&grid(&i["grid"]), &Proj::of(&i["proj"]));
            let one = |o: &HeatmapAxisOverlay| {
                json!({
                    "edges": o.edges.as_ref().map_or(Value::Null, |e| json!([cpj(&e[0]), cpj(&e[1])])),
                    "tickPoints": o.tick_points.iter().map(cpj).collect::<Vec<_>>(),
                    "ids": if o.prefix.is_some() { json!((0..o.tick_points.len()).map(|k| o.tick_id(k)).collect::<Vec<_>>()) } else { Value::Null },
                })
            };
            json!({"x": one(&x), "y": one(&y)})
        }
        "heatmapAxisSpans" | "heatmapGridToParams" | "resolveHeatmapGrid" => {
            if i.get("noAxes").is_some() {
                return Some(heatmap_axis_spans(&HashMap::new(), None).map_or(Value::Null, |_| json!("frame")));
            }
            let proj = Proj::of(&i["proj"]);
            let fp = Frame(&proj, i["frameHasDataToPixel"].as_bool().unwrap());
            let pl = placed(&i["placed"]);
            let frame = heatmap_axis_spans(&pl, Some(&fp));
            match c.fn_name.as_str() {
                "heatmapAxisSpans" => frame.map_or(Value::Null, |f| json!({"x": earr(&f.x), "y": earr(&f.y)})),
                "heatmapGridToParams" => heatmap_grid_to_params(&grid(&i["grid"]), &frame?).map_or(Value::Null, |p| json!({"x": earr(&p.x), "y": earr(&p.y)})),
                _ => {
                    let params = HeatmapGridParams { x: arr(&i["params"]["x"]), y: arr(&i["params"]["y"]), axis_at: None };
                    resolve_heatmap_grid(&params, &frame?).map_or(Value::Null, |g| gj(&g))
                }
            }
        }
        "heatmapAxisStamp" => {
            let o = options(&i["options"]);
            heatmap_axis_stamp(&placed(&i["placed"]), o.as_ref()).map_or(Value::Null, |s| stamp_json(&s))
        }
        "heatmapAxisMovedKind" | "heatmapAxisMoved" => {
            let o = options(&i["options"]);
            let s = stamp_of(&i["stamp"]);
            let pl = placed(&i["placed"]);
            if c.fn_name == "heatmapAxisMoved" {
                json!(heatmap_axis_moved(s.as_ref(), &pl, o.as_ref()))
            } else {
                heatmap_axis_moved_kind(s.as_ref(), &pl, o.as_ref()).map_or(Value::Null, |k| json!(k.as_str()))
            }
        }
        "reindexCellReadings" => {
            let (r, d) = reindex_cell_readings(&readings(&i["readings"]), &grid(&i["before"]), &grid(&i["after"]));
            json!({"readings": rj(&r), "dropped": d})
        }
        "setCellReading" | "setCellReadingAt" => {
            let before = readings(&i["readings"]);
            let (col, row) = (i["col"].as_u64().unwrap() as usize, i["row"].as_u64().unwrap() as usize);
            let res = if c.fn_name == "setCellReading" {
                let sc = if i["scale"] == 0 { &scales[0].1 } else { &scales.iter().find(|s| s.0).unwrap_or(&scales[0]).1 };
                set_cell_reading(&before, sc, col, row, i["text"].as_str().unwrap())
            } else {
                set_cell_reading_at(&before, col, row, num(&i["t"]))
            };
            match res {
                Ok(r) => json!({"readings": rj(&r), "error": null}),
                Err(e) => json!({"readings": rj(&before), "error": e}),
            }
        }
        "clearCellReading" => rj(&clear_cell_reading(&readings(&i["readings"]), i["col"].as_u64().unwrap() as usize, i["row"].as_u64().unwrap() as usize)),
        "heatmapGridLine" => {
            let g = if i["grid"].is_null() { None } else { Some((i["grid"]["columns"].as_u64().unwrap() as usize, i["grid"]["rows"].as_u64().unwrap() as usize)) };
            json!(heatmap_grid_line(g, (num(&i["declared"]["columns"]), num(&i["declared"]["rows"]))))
        }
        "heatmapRegenerateWarning" => {
            let g = if i["grid"].is_null() { None } else { Some(grid(&i["grid"])) };
            json!(heatmap_regenerate_warning(g.as_ref()))
        }
        "heatmapGridSummary" => {
            let g = if i["grid"].is_null() { None } else { Some(grid(&i["grid"])) };
            json!(heatmap_grid_summary(g.as_ref()))
        }
        "noteRetiresOnRead" => json!(note_retires_on_read(if i["kind"] == "detection" { GridNoteKind::Detection } else { GridNoteKind::Provenance })),
        "isDividerHandle" => json!(is_divider_handle(i["id"].as_str().unwrap())),
        "dragDivider" => drag_divider(&grid(&i["grid"]), i["id"].as_str().unwrap(), (num(&i["data"]["x"]), num(&i["data"]["y"]))).map_or(Value::Null, |g| gj(&g)),
        "describeDivider" => describe_divider(&grid(&i["grid"]), i["id"].as_str().unwrap())
            .map_or(Value::Null, |d| json!({"axis": if d.x_axis { "x" } else { "y" }, "index": d.index, "value": enc(d.value)})),
        "addDivider" => add_divider(&grid(&i["grid"]), i["axis"] == "x").map_or(Value::Null, |(g, h)| json!({"grid": gj(&g), "handleId": h})),
        "removeDividerHandle" => remove_divider_handle(&grid(&i["grid"]), i["id"].as_str().unwrap()).map_or(Value::Null, |g| gj(&g)),
        "detectGrid" => {
            let (data, w, h) = image_of(i["image"]["file"].as_str().unwrap());
            let proj = Proj::of(&i["proj"]);
            let fwd = ForwardOnly(&proj);
            let axes: &dyn PixelProjector = if i["noInverse"].as_bool().unwrap() { &fwd } else { &proj };
            let opts = DetectGridOptions { columns: opt_num(&i["options"]["columns"]), rows: opt_num(&i["options"]["rows"]) };
            let r = detect_grid(&SourceImage { data: &data, width: w, height: h }, axes, &grid(&i["current"]), &opts);
            json!({"grid": r.grid.as_ref().map_or(Value::Null, gj), "message": r.message, "agrees": r.agrees})
        }
        "readHeatmapCells" => {
            let (data, w, h) = image_of(i["image"]["file"].as_str().unwrap());
            let image = SourceImage { data: &data, width: w, height: h };
            let scale = build_color_scale(&placed(&i["placed"]), &image, i["log"].as_bool().unwrap()).unwrap();
            let kinds = HeatmapAxisKinds { x: kind(i["kinds"]["x"].as_str().unwrap()), y: kind(i["kinds"]["y"].as_str().unwrap()) };
            let r = read_heatmap_cells(&image, &Proj::of(&i["proj"]), &grid(&i["grid"]), &scale, &labels(&i["labels"]), kinds, &readings(&i["readings"]));
            json!({"rows": r.rows.iter().map(row_json).collect::<Vec<_>>(), "summary": r.summary, "error": r.error})
        }
        "cellKeysInRect" => {
            let proj = Proj::of(&i["proj"]);
            let rows: Vec<HeatmapRow> = i["rows"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| HeatmapRow {
            range: None,
                    col: r["col"].as_u64().unwrap() as usize,
                    row: r["row"].as_u64().unwrap() as usize,
                    x_min: 0.0,
                    x_max: 0.0,
                    y_min: 0.0,
                    y_max: 0.0,
                    x_centre: num(&r["xCentre"]),
                    y_centre: num(&r["yCentre"]),
                    value: None,
                    rgb: None,
                    key_rgb: None,
                    source: CellSource::Colour,
                    key_position: None,
                    uniformity: 1.0,
                    warning: String::new(),
                    x_label: String::new(),
                    y_label: String::new(),
                    x_is_category: false,
                    y_is_category: false,
                })
                .collect();
            let below = opt_num(&i["nullBelow"]);
            let to_pixel = |x: f64, y: f64| if below.is_some_and(|b| x < b) { None } else { Some(proj.to_px(x, y)) };
            let rc = &i["rect"];
            json!(cell_keys_in_rect(&rows, (num(&rc["x"]), num(&rc["y"]), num(&rc["width"]), num(&rc["height"])), &to_pixel))
        }
        _ => return None,
    })
}

#[test]
fn heatmap_run_matches_the_typescript() {
    let scales = kept_scales();
    replay("engine_heatmap_run", 0.0, |c| run(c, &scales));
}
