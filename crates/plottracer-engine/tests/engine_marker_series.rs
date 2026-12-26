mod common;
use common::*;
use plottracer_core::algorithms::color_filter::{FilterRegion, Rgb};
use plottracer_core::algorithms::segment_fill::Point2D;
use plottracer_engine::marker_series::*;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Mutex;

fn checksum(d: &[u8]) -> u64 {
    d.iter().fold(0u64, |h, &b| (h * 31 + b as u64) % 1_000_000_007)
}
fn ep(p: &Point2D) -> Value {
    json!({ "x": enc(p.x), "y": enc(p.y) })
}
fn pts(v: &Value) -> Vec<Point2D> {
    v.as_array().unwrap().iter().map(|p| Point2D { x: num(&p["x"]), y: num(&p["y"]) }).collect()
}
fn per(v: &[Vec<Point2D>]) -> Value {
    Value::Array(v.iter().map(|l| Value::Array(l.iter().map(ep).collect())).collect())
}

/// The true markers of a fixture, per series.
fn true_markers(png: &str) -> Vec<Vec<(f64, f64)>> {
    let path = repo_root().join(png.replace(".png", ".json"));
    let v: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    v["series"].as_array().unwrap().iter().map(|s| s["markers"].as_array().unwrap().iter().map(|q| (num(&q[0]), num(&q[1]))).collect()).collect()
}

/// Ours may leave out points today's app gives, but adds none, and still reads each true marker today's app reads.
/// Where the case left a kind of marker out of the legend, one may be missed: two open ones drawn over each other,
/// which nothing in the legend can take apart.
fn only_leaves_out(theirs: &Value, ours: &[Vec<Point2D>], truth: &[(f64, f64)], all_named: bool) -> Result<(), String> {
    let theirs: Vec<Vec<Point2D>> = theirs.as_array().unwrap().iter().map(pts).collect();
    for (e, l) in ours.iter().enumerate() {
        if let Some(p) = l.iter().find(|p| !theirs[e].contains(p)) {
            return Err(format!("entry {e}: {p:?} is not in today's app"));
        }
    }
    let read = |by: &[Vec<Point2D>], q: &(f64, f64)| by.iter().flatten().any(|p| (p.x - q.0).hypot(p.y - q.1) <= 3.0);
    let missed: Vec<_> = truth.iter().filter(|q| read(&theirs, q) && !read(ours, q)).collect();
    if missed.len() > usize::from(!all_named) { Err(format!("no longer read: {missed:?}")) } else { Ok(()) }
}

/// The generator's recording session, mirrored.
struct Recorder {
    log: Vec<Value>,
    active: usize,
    ds: Vec<(String, usize)>,
}

impl MarkerSeriesSession for Recorder {
    fn get_dataset_infos(&self) -> Vec<DatasetInfo> {
        self.ds.iter().enumerate().map(|(index, (name, n))| DatasetInfo { index, name: name.clone(), point_count: *n }).collect()
    }
    fn get_active_dataset_index(&self) -> usize {
        self.active
    }
    fn set_active_dataset(&mut self, i: usize) {
        self.log.push(json!(["setActiveDataset", i]));
        self.active = i;
    }
    fn clear_points(&mut self) {
        self.log.push(json!(["clearPoints"]));
        self.ds[self.active].1 = 0;
    }
    fn add_dataset(&mut self) -> usize {
        self.ds.push((format!("Series {}", self.ds.len() + 1), 0));
        self.log.push(json!(["addDataset"]));
        self.ds.len() - 1
    }
    fn rename_dataset(&mut self, i: usize, name: &str) -> Option<String> {
        self.log.push(json!(["renameDataset", i, name]));
        if self.ds.iter().enumerate().any(|(k, d)| k != i && d.0.trim() == name.trim()) {
            return Some(format!("A series called \"{name}\" already exists."));
        }
        self.ds[i].0 = name.to_string();
        None
    }
    fn set_dataset_color(&mut self, i: usize, rgb: Rgb) {
        self.log.push(json!(["setDatasetColor", i, [rgb[0], rgb[1], rgb[2]]]));
    }
    fn add_segment_fill_points(&mut self, points: &[Point2D]) -> usize {
        self.log.push(json!(["addSegmentFillPoints", points.len()]));
        self.ds[self.active].1 += points.len();
        points.len()
    }
    fn give_back_name(&mut self, i: usize, relations_stay: bool) {
        self.log.push(json!(["giveBackName", i, relations_stay]));
    }
}

fn sample_box(v: &Value) -> Option<SampleBox> {
    if v.is_null() {
        None
    } else {
        Some(SampleBox { x0: num(&v["x0"]), y0: num(&v["y0"]), x1: num(&v["x1"]), y1: num(&v["y1"]) })
    }
}

#[test]
fn matches_the_typescript() {
    let images: Mutex<HashMap<String, Image>> = Mutex::new(HashMap::new());
    let image = |path: &str| -> (usize, usize, Vec<u8>) {
        let mut m = images.lock().unwrap();
        let img = m.entry(path.to_string()).or_insert_with(|| read_png(path));
        (img.width, img.height, img.data.clone())
    };
    replay("engine_marker_series", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "checksum" => {
                let (w, h, d) = image(i[0].as_str().unwrap());
                json!({ "width": w, "height": h, "sum": checksum(&d) })
            }
            "readMarkerSeries" => {
                let inp = &i[0];
                let (w, h, legend) = image(inp["path"].as_str().unwrap());
                // the legend masked as the generator masked it: its clamped box painted with the paper around it
                let mut data = legend.clone();
                if let Some(b) = inp["blank"].as_object() {
                    let (x0, y0, bw, bh) = (b["x"].as_u64().unwrap() as usize, b["y"].as_u64().unwrap() as usize, b["width"].as_u64().unwrap() as usize, b["height"].as_u64().unwrap() as usize);
                    let rgb: Vec<u8> = b["rgb"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap() as u8).collect();
                    for y in y0..y0 + bh {
                        for x in x0..x0 + bw {
                            let k = (y * w + x) * 4;
                            data[k..k + 4].copy_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
                        }
                    }
                }
                let region = inp["region"].as_object().map(|r| FilterRegion {
                    x: num(&r["x"]),
                    y: num(&r["y"]),
                    width: num(&r["width"]),
                    height: num(&r["height"]),
                });
                let input = MarkerSeriesInput {
                    data: &data,
                    legend_data: &legend,
                    width: w,
                    height: h,
                    target: [num(&inp["target"][0]), num(&inp["target"][1]), num(&inp["target"][2])],
                    region,
                    min_diameter: num(&inp["minDiameter"]),
                    samples: inp["samples"].as_array().unwrap().iter().map(sample_box).collect(),
                };
                let p = read_marker_series(&input);
                if p.told {
                    let truth = true_markers(inp["path"].as_str().unwrap());
                    let all_named = p.per_entry.len() == truth.len() && p.unmeasured.is_empty() && p.same_marker_as.is_empty();
                    if let Err(why) = only_leaves_out(&c.output["perEntry"], &p.per_entry, &truth.concat(), all_named) {
                        return Some(json!(why));
                    }
                    // the points, and the doubt and empty entries that follow from them, are ours; the rest is theirs
                    let mut out = c.output.clone();
                    out["told"] = json!(p.told);
                    out["unmeasured"] = json!(p.unmeasured);
                    out["sameMarkerAs"] = p.same_marker_as.iter().map(|&(entry, a)| json!({ "entry": entry, "as": a })).collect();
                    return Some(out);
                }
                json!({
                    "told": p.told,
                    "perEntry": per(&p.per_entry),
                    "doubtful": p.doubtful.iter().map(|d| json!({ "entry": d.entry, "count": d.count, "like": d.like, "at": ep(&d.at) })).collect::<Vec<_>>(),
                    "empty": p.empty,
                    "unmeasured": p.unmeasured,
                    "sameMarkerAs": p.same_marker_as.iter().map(|&(entry, a)| json!({ "entry": entry, "as": a })).collect::<Vec<_>>(),
                })
            }
            "onDrawnMarkers" => {
                let p: Vec<Vec<Point2D>> = i[0].as_array().unwrap().iter().map(pts).collect();
                let d: Vec<(f64, f64)> = i[1].as_array().unwrap().iter().map(|q| (num(&q[0]), num(&q[1]))).collect();
                per(&on_drawn_markers(&p, &d))
            }
            "fileMarkerSeries" => {
                let inp = &i[0];
                let mut s = Recorder {
                    log: Vec::new(),
                    active: 0,
                    ds: inp["ds"].as_array().unwrap().iter().map(|d| (d["name"].as_str().unwrap().to_string(), d["pointCount"].as_u64().unwrap() as usize)).collect(),
                };
                let names: Vec<String> = inp["names"].as_array().unwrap().iter().map(|n| n.as_str().unwrap().to_string()).collect();
                let per_entry: Option<Vec<Vec<Point2D>>> = inp["perEntry"].as_array().map(|a| a.iter().map(pts).collect());
                let colour = [num(&inp["colour"][0]), num(&inp["colour"][1]), num(&inp["colour"][2])];
                let out = file_marker_series(&mut s, inp["into"].as_u64().unwrap() as usize, &names, colour, per_entry.as_deref());
                json!({
                    "out": out.iter().map(|o| json!({ "points": o.points, "refused": o.refused, "at": o.at })).collect::<Vec<_>>(),
                    "log": s.log,
                    "ds": s.ds.iter().map(|(n, k)| json!({ "name": n, "pointCount": k })).collect::<Vec<_>>(),
                })
            }
            _ => return None,
        })
    });
}

/// Black ink on white, and the plan for its two legend markers: a filled square at 10,10 and an open one at 10,30.
fn plan_of(draw: impl Fn(&mut dyn FnMut(i64, i64))) -> MarkerSeriesPlan {
    let (w, h) = (300usize, 200usize);
    let mut data = vec![255u8; w * h * 4];
    let mut ink = |x: i64, y: i64| data[(y as usize * w + x as usize) * 4..][..3].fill(0);
    square(&mut ink, 10, 10, true);
    square(&mut ink, 10, 30, false);
    draw(&mut ink);
    let sample = |y: f64| Some(SampleBox { x0: 3.0, y0: y - 7.0, x1: 17.0, y1: y + 7.0 });
    read_marker_series(&MarkerSeriesInput {
        data: &data,
        legend_data: &data,
        width: w,
        height: h,
        target: [0.0, 0.0, 0.0],
        region: Some(FilterRegion { x: 40.0, y: 5.0, width: 255.0, height: 190.0 }),
        min_diameter: 3.0,
        samples: vec![sample(10.0), sample(30.0)],
    })
}
fn square(ink: &mut dyn FnMut(i64, i64), x: i64, y: i64, filled: bool) {
    for dy in -5i64..=5 {
        for dx in -5i64..=5 {
            if filled || dx.abs() == 5 || dy.abs() == 5 {
                ink(x + dx, y + dy);
            }
        }
    }
}
fn read_at(p: &MarkerSeriesPlan) -> Vec<(i64, i64)> {
    let mut v: Vec<(i64, i64)> = p.per_entry.iter().flatten().map(|q| (q.x.floor() as i64, q.y.floor() as i64)).collect();
    v.sort();
    v
}

#[test]
fn a_dashed_line_among_the_markers_is_not_read_as_markers() {
    let at = [(70, 60), (120, 60), (170, 60), (220, 60)];
    let p = plan_of(|ink| {
        for (k, &(x, y)) in at.iter().enumerate() {
            square(ink, x, y, k % 2 == 0);
        }
        for x in (50..280).filter(|x| x % 12 < 7) {
            for y in 120..123 {
                ink(x, y);
            }
        }
    });
    assert!(p.told);
    assert_eq!(read_at(&p), at, "the four markers and no dash");
}

#[test]
fn a_marker_no_entry_names_is_still_read_and_said_to_be_doubtful() {
    let p = plan_of(|ink| {
        for x in [70, 120, 170] {
            square(ink, x, 60, true);
        }
        // a plus: little ink, but as wide and tall as the others
        for d in -5..=5 {
            ink(220 + d, 60);
            ink(220, 60 + d);
        }
    });
    assert_eq!(read_at(&p), [(70, 60), (120, 60), (170, 60), (220, 60)]);
    assert_eq!(p.doubtful.iter().map(|d| d.count).sum::<usize>(), 1);
}
