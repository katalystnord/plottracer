mod common;
use common::*;
use plottracer_core::algorithms::find_lines::from_drawing::PlacedShape;
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_engine::data_area::DataArea;
use plottracer_engine::drawing_placement::PlacedText;
use plottracer_engine::label_calibration::{AxesFromLabels, AxisFromLabels, AxisRead, CalPoint, LabelPair, Side};
use plottracer_engine::picture_axes::*;
use serde_json::{json, Map, Value};

fn fnv(values: &[u8]) -> u32 {
    let mut h: u32 = 2166136261;
    for &v in values {
        h ^= v as u32;
        h = h.wrapping_mul(16777619);
    }
    h
}
fn bx(v: &Value) -> IBox {
    IBox { x0: num(&v["x0"]), y0: num(&v["y0"]), x1: num(&v["x1"]), y1: num(&v["y1"]) }
}
fn side(v: &Value) -> Option<Side> {
    Some(match v.as_str()? {
        "bottom" => Side::Bottom,
        "top" => Side::Top,
        "left" => Side::Left,
        "right" => Side::Right,
        _ => return None,
    })
}
/// An AxisFromLabels as the TypeScript writes it.
fn axis_of(v: &Value) -> AxisFromLabels {
    let outcome = if v["ok"].as_bool().unwrap() {
        Ok(AxisRead { log: v["log"].as_bool().unwrap(), side: side(&v["side"]).unwrap(), second: side(&v["second"]) })
    } else {
        Err(v["reason"].as_str().unwrap().to_string())
    };
    AxisFromLabels {
        axis: v["axis"].as_str().unwrap().chars().next().unwrap(),
        outcome,
        pairs: v["pairs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| LabelPair {
                value: num(&p["value"]),
                label: p["label"].as_str().unwrap().to_string(),
                label_box: bx(&p["labelBox"]),
                tick: [num(&p["tick"][0]), num(&p["tick"][1])],
                vetted: None,
            })
            .collect(),
        unused: Vec::new(),
        past: None,
    }
}
fn read_of(v: &Value) -> AxesFromLabels {
    AxesFromLabels { x: axis_of(&v["x"]), y: axis_of(&v["y"]), points: None, data_area: None, tick_labels: None, bars: vec![], key: None, right: None, by_bars: false }
}
fn rj(r: &DataArea) -> Value {
    json!({ "x": enc(r.x), "y": enc(r.y), "width": enc(r.width), "height": enc(r.height) })
}
fn bj(b: &IBox) -> Value {
    json!({ "x0": enc(b.x0), "y0": enc(b.y0), "x1": enc(b.x1), "y1": enc(b.y1) })
}
fn opt_num(v: &Value) -> Option<f64> {
    if v.is_null() { None } else { Some(num(v)) }
}
fn dets(v: &Value) -> Vec<Detection> {
    v.as_array().unwrap().iter().map(|d| Detection { cls: d["cls"].as_str().unwrap().to_string(), r#box: bx(&d["box"]), score: num(&d["score"]) }).collect()
}
fn reads(v: &Value) -> Vec<Vec<CropRead>> {
    v.as_array().unwrap().iter().map(|rs| rs.as_array().unwrap().iter().map(|r| CropRead { text: r["text"].as_str().unwrap().to_string(), confidence: num(&r["confidence"]) }).collect()).collect()
}
fn words(v: &Value) -> Vec<Vec<BandWord>> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|ws| ws.as_array().unwrap().iter().map(|w| BandWord { text: w["text"].as_str().unwrap().to_string(), confidence: num(&w["confidence"]), bbox: bx(&w["bbox"]) }).collect())
        .collect()
}
fn crops(v: &Value) -> Vec<LabelCrop> {
    v.as_array().unwrap().iter().map(|c| LabelCrop { r#box: bx(&c["box"]), turns: c["turns"].as_array().unwrap().iter().map(|t| t.as_u64().unwrap() as u16).collect() }).collect()
}
fn crops_j(cs: &[LabelCrop]) -> Value {
    Value::Array(cs.iter().map(|c| json!({ "box": bj(&c.r#box), "turns": c.turns })).collect())
}
fn bands(v: &Value) -> Vec<LabelBand> {
    v.as_array().unwrap().iter().map(|b| LabelBand { axis: b["axis"].as_str().unwrap().chars().next().unwrap(), r#box: bx(&b["box"]), factor: num(&b["factor"]) }).collect()
}
fn bands_j(bs: &[LabelBand]) -> Value {
    Value::Array(bs.iter().map(|b| json!({ "axis": b.axis.to_string(), "box": bj(&b.r#box), "factor": enc(b.factor) })).collect())
}
fn texts(v: &Value) -> Vec<PlacedText> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|t| PlacedText {
            str: t["str"].as_str().unwrap().to_string(),
            r#box: bx(&t["box"]),
            size: num(&t["size"]),
            confidence: opt_num(&t["confidence"]),
            alternatives: t["alternatives"].as_array().map(|a| a.iter().map(|s| s.as_str().unwrap().to_string()).collect()),
        })
        .collect()
}
fn texts_j(ts: &[PlacedText]) -> Value {
    Value::Array(
        ts.iter()
            .map(|t| {
                let mut m = Map::new();
                m.insert("str".into(), json!(t.str));
                m.insert("box".into(), bj(&t.r#box));
                m.insert("size".into(), enc(t.size));
                if let Some(c) = t.confidence {
                    m.insert("confidence".into(), enc(c));
                }
                if let Some(a) = &t.alternatives {
                    m.insert("alternatives".into(), json!(a));
                }
                Value::Object(m)
            })
            .collect(),
    )
}
fn shapes_j(ss: &[PlacedShape]) -> Value {
    Value::Array(
        ss.iter()
            .map(|s| {
                json!({
                    "subs": s.subs.iter().map(|sp| sp.iter().map(|p| json!([enc(p[0]), enc(p[1])])).collect::<Vec<_>>()).collect::<Vec<_>>(),
                    "stroked": s.stroked, "filled": s.filled,
                    "stroke": s.stroke.iter().map(|v| enc(*v)).collect::<Vec<_>>(), "fill": s.fill.iter().map(|v| enc(*v)).collect::<Vec<_>>(),
                    "lineWidth": enc(s.line_width), "dash": Value::Null, "confidence": enc(s.confidence.unwrap()),
                })
            })
            .collect(),
    )
}
fn axis_j(a: &AxisFromLabels) -> Value {
    let mut m = Map::new();
    m.insert("axis".into(), json!(a.axis.to_string()));
    match &a.outcome {
        Ok(r) => {
            m.insert("ok".into(), json!(true));
            m.insert("log".into(), json!(r.log));
            m.insert("side".into(), json!(r.side.as_str()));
            m.insert("second".into(), r.second.map_or(Value::Null, |s| json!(s.as_str())));
        }
        Err(reason) => {
            m.insert("ok".into(), json!(false));
            m.insert("reason".into(), json!(reason));
        }
    }
    m.insert(
        "pairs".into(),
        Value::Array(
            a.pairs
                .iter()
                .map(|p| {
                    let mut o = Map::new();
                    o.insert("value".into(), enc(p.value));
                    o.insert("label".into(), json!(p.label));
                    o.insert("labelBox".into(), bj(&p.label_box));
                    o.insert("tick".into(), json!([enc(p.tick[0]), enc(p.tick[1])]));
                    if let Some((read, how)) = &p.vetted {
                        o.insert("vetted".into(), json!({ "read": read, "how": how.as_str() }));
                    }
                    Value::Object(o)
                })
                .collect(),
        ),
    );
    m.insert("unused".into(), Value::Array(a.unused.iter().map(|u| json!({ "label": u.label, "box": bj(&u.r#box), "reason": u.reason })).collect()));
    Value::Object(m)
}
fn read_j(r: &AxesFromLabels) -> Value {
    let mut m = Map::new();
    m.insert("x".into(), axis_j(&r.x));
    m.insert("y".into(), axis_j(&r.y));
    m.insert("points".into(), r.points.as_ref().map_or(Value::Null, |ps| Value::Array(ps.iter().map(|p| json!({ "px": enc(p.px), "py": enc(p.py), "x": enc(p.x), "y": enc(p.y) })).collect())));
    if let Some(a) = &r.data_area {
        m.insert("dataArea".into(), rj(a));
    }
    if let Some(t) = &r.tick_labels {
        m.insert("tickLabels".into(), Value::Array(t.iter().map(bj).collect()));
    }
    Value::Object(m)
}
/// A read given as input, its points included.
fn read_in(v: &Value) -> AxesFromLabels {
    let mut r = read_of(v);
    r.points = v["points"].as_array().map(|ps| ps.iter().map(|p| CalPoint { px: num(&p["px"]), py: num(&p["py"]), x: num(&p["x"]), y: num(&p["y"]) }).collect());
    r
}
fn on(v: &Value) -> Option<f64> {
    opt_num(v)
}

#[test]
fn matches_the_typescript() {
    replay("engine_picture_axes", 0.0, |c| {
        let i = &c.input;
        let size = |v: &Value| (num(&v["width"]), num(&v["height"]));
        Some(match c.fn_name.as_str() {
            "pngChecksum" => {
                let im = read_png(i[0].as_str().unwrap());
                json!({ "width": im.width, "height": im.height, "hash": fnv(&im.data) })
            }
            "labelCrops" => {
                let (w, h) = size(&i[1]);
                crops_j(&label_crops(&dets(&i[0]), w, h))
            }
            "cropTexts" => texts_j(&crop_texts(&crops(&i[0]), &reads(&i[1]))),
            "labelBands" => {
                let (w, h) = size(&i[1]);
                bands_j(&label_bands(&dets(&i[0]), w, h))
            }
            "labelTexts" => texts_j(&label_texts(&crops(&i[0]), &reads(&i[1]), &bands(&i[2]), &words(&i[3]))),
            "labelTicks" => shapes_j(&label_ticks(&texts(&i[0]), &dets(&i[1]), num(&i[2]))),
            "legendFromDetections" => legend_from_detections(&dets(&i[0])).map_or(Value::Null, |r| rj(&r)),
            "pictureAxes" => {
                let (w, h) = size(&i[3]);
                let im = i[4].as_str().map(read_png);
                let src = im.as_ref().map(|im| Picture { data: &im.data, width: im.width, height: im.height });
                read_j(&picture_axes(&dets(&i[0]), &reads(&i[1]), &words(&i[2]), w, h, src))
            }
            "axisLinesNear" => {
                let im = read_png(i[0].as_str().unwrap());
                let l = axis_lines_near(Picture { data: &im.data, width: im.width, height: im.height }, &dets(&i[1]));
                let o = |v: Option<f64>| v.map_or(Value::Null, enc);
                json!({ "x": o(l.x), "y": o(l.y), "right": o(l.right), "top": o(l.top) })
            }
            "inkBox" => {
                let im = read_png(i[0].as_str().unwrap());
                bj(&ink_box(&im.data, im.width, im.height, &bx(&i[1])))
            }
            "onAxisLines" => {
                let l = &i[1];
                read_j(&on_axis_lines(&read_in(&i[0]), &AxisLines { x: on(&l["x"]), y: on(&l["y"]), right: on(&l["right"]), top: on(&l["top"]) }))
            }
            "atCorners" => read_j(&at_corners(&read_in(&i[0]), &bx(&i[1]))),
            _ => return None,
        })
    });
}
