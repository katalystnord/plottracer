//! What the models read off each of many figures, one line of JSON a figure, for `rust/benchmark/score_axes.py`:
//! `PLOTTRACER_MODELS=... read_figures LIST.txt [PART/PARTS] > out.jsonl`
use plottracer_engine::heatmap_axes::heatmap_from_labels;
use plottracer_engine::label_calibration::AxisFromLabels;
use plottracer_models::reader::{ModelDirs, Reader};
use plottracer_models::{picture::Picture, runtime::{Gpu, Stop}};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

fn axis(a: &AxisFromLabels) -> Value {
    match &a.outcome {
        Ok(o) => json!({ "ok": true, "log": o.log, "pairs": a.pairs.iter().map(|p| (p.value, p.tick)).collect::<Vec<_>>() }),
        Err(why) => json!({ "ok": false, "reason": why }),
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let list = std::fs::read_to_string(args.next().expect("a list of figures")).expect("the list");
    let part = args.next().unwrap_or_else(|| "0/1".into());
    let (part, parts) = part.split_once('/').expect("PART/PARTS");
    let (part, parts): (usize, usize) = (part.parse().unwrap(), parts.parse().unwrap());
    let mut reader = Reader::new(ModelDirs::find(), Gpu::new(None));
    for file in list.lines().skip(part).step_by(parts) {
        let Ok(img) = image::open(file) else {
            eprintln!("not read: {file}");
            continue;
        };
        let img = img.to_rgba8();
        let Some(pic) = Picture::new(&img, img.width() as usize, img.height() as usize) else { continue };
        let stop = Stop::after(Duration::from_secs(120));
        let t = Instant::now();
        let types = reader.classify(&plottracer_engine::figure_type::OWN, &pic, &stop).ok();
        let dets = reader.detect_elements(&pic, &stop).unwrap_or_default();
        let axes = reader.read_axes_from(&pic, &dets, &stop);
        let seen: Vec<_> = dets.iter().filter(|d| d.score >= 0.3).map(|d| (d.cls.clone(), d.score, [d.r#box.x0, d.r#box.y0, d.r#box.x1, d.r#box.y1])).collect();
        let src = plottracer_engine::picture_axes::Picture { data: &img, width: img.width() as usize, height: img.height() as usize };
        let heatmap = axes.as_ref().ok().and_then(|a| heatmap_from_labels(a, src)).map(|h| {
            let c = h.corners;
            json!({ "corners": [c.x0, c.y0, c.x1, c.y1], "x": format!("{:?}", h.x), "y": format!("{:?}", h.y), "columns": h.columns, "rows": h.rows })
        });
        let read = axes.map_or_else(|e| json!({ "error": e }), |a| json!({ "x": axis(&a.x), "y": axis(&a.y), "right": a.right.as_ref().map(axis), "frame": a.data_area.map(|d| [d.x, d.y, d.width, d.height]), "key": a.key }));
        println!("{}", json!({ "file": file, "ms": t.elapsed().as_millis() as u64, "types": types, "dets": seen, "axes": read, "heatmap": heatmap }));
    }
}
