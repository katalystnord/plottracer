//! What Auto-extract reads on many figures, as a person gets it who has set the plot box and marked the legend.
//!
//! `extract_figures JOBS.jsonl [PART/PARTS] > out.jsonl`. A job is `{"file", "config", "box": [x0,y0,x1,y1],
//! "legend": [x0,y0,x1,y1] or null}`; the answer has every series' name, color, points and markers, in the picture's
//! own pixels. With `PLOTTRACER_KEEP=FOLDER` what the models answered is kept there by the pixels they were shown, so
//! only the rules run again. `benchmark/score_series.py` makes the jobs from CHART-Info's ground truth and scores the answers.

use plottracer_app::extraction::{FigureReaders, RunKind};
use plottracer_app::raster::Raster;
use plottracer_app::workspace::Workspace;
use plottracer_core::algorithms::find_lines::labels::RawRead;
use plottracer_engine::data_area::DataArea;
use plottracer_engine::image_edit::CropRect;
use plottracer_engine::legend_read::OcrWord;
use plottracer_engine::ocr_words_to_ticks::TickReading;
use plottracer_engine::picture_axes::Detection;
use plottracer_engine::seen_markers::SeenMarker;
use plottracer_engine::tool_mode::ToolMode;
use plottracer_models::reader::{Band, ModelDirs};
use plottracer_models::Models;
use serde::{de::DeserializeOwned, Serialize};
use serde_json::{json, Value};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

fn main() {
    let mut args = std::env::args().skip(1);
    let jobs = std::fs::read_to_string(args.next().expect("JOBS.jsonl")).unwrap();
    let part = args.next().unwrap_or_else(|| "0/1".into());
    let (part, parts) = part.split_once('/').expect("PART/PARTS");
    let (part, parts): (usize, usize) = (part.parse().unwrap(), parts.parse().unwrap());
    let models = Models::new(ModelDirs::find(), None);
    for line in jobs.lines().skip(part).step_by(parts) {
        let job: Value = serde_json::from_str(line).unwrap();
        let t = std::time::Instant::now();
        let mut out = read(&job, &models).unwrap_or_else(|e| json!({ "error": e }));
        out["file"] = job["file"].clone();
        out["ms"] = json!(t.elapsed().as_millis() as u64);
        println!("{out}");
    }
}

/// The models, asked once for each picture: the same pixels give the same answer.
struct Kept {
    models: Arc<dyn FigureReaders>,
    folder: std::path::PathBuf,
}

impl Kept {
    fn ask<T: Serialize + DeserializeOwned>(&self, what: &str, img: &Raster, ask: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
        let mut h = DefaultHasher::new();
        (what, img.width, img.height, &img.rgba[..]).hash(&mut h);
        let file = self.folder.join(format!("{:016x}.json", h.finish()));
        if let Some(kept) = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()) {
            return Ok(kept);
        }
        let answer = ask()?;
        // written beside it first: another part of the run may be reading
        let half = file.with_extension(std::process::id().to_string());
        std::fs::write(&half, serde_json::to_vec(&answer).unwrap()).and_then(|()| std::fs::rename(&half, &file)).map_err(|e| e.to_string())?;
        Ok(answer)
    }
}

impl FigureReaders for Kept {
    fn elements(&self, img: &Raster) -> Result<Vec<Detection>, String> {
        self.ask("elements", img, || self.models.elements(img))
    }
    fn markers(&self, img: &Raster) -> Result<Vec<SeenMarker>, String> {
        self.ask("markers", img, || self.models.markers(img))
    }
    fn words(&self, img: &Raster, part: &CropRect, whiten_color: bool) -> Result<Vec<OcrWord>, String> {
        self.ask(&format!("words {part:?} {whiten_color}"), img, || self.models.words(img, part, whiten_color))
    }
    fn names(&self, img: &Raster, band: Band) -> Result<Vec<TickReading>, String> {
        self.models.names(img, band)
    }
    fn label(&self, crop: &Raster) -> Result<RawRead, String> {
        self.models.label(crop)
    }
}

fn corners(v: &Value) -> Option<[f64; 4]> {
    let v: Vec<f64> = v.as_array()?.iter().filter_map(Value::as_f64).collect();
    v.try_into().ok()
}

fn read(job: &Value, models: &Models) -> Result<Value, String> {
    let file = job["file"].as_str().ok_or("no file")?;
    let img = Raster::open(std::path::Path::new(file))?;
    let mut app = plottracer_app::app::PlotTracerApp::default();
    app.use_models(models.clone());
    let w: &mut Workspace = &mut app.w;
    if let Some(folder) = std::env::var_os("PLOTTRACER_KEEP") {
        let models = w.extraction.inputs.readers.take().ok_or("no models")?;
        w.extraction.inputs.readers = Some(Arc::new(Kept { models, folder: folder.into() }));
    }
    let config = job["config"].as_str().unwrap_or("xy");
    w.change_type(config);
    w.open_image(Arc::new(img), "figure".into());
    w.canvas_size = (1200.0, 900.0);
    w.capture_figure();
    if job["horizontal"] == true {
        w.set_axes_option("isRotated", "true");
    }
    let [x0, y0, x1, y1] = corners(&job["box"]).ok_or("no box")?;
    // the plot box's own corners, for the scale; what is scored is where things were read, not their values
    let on_x = config == "bar" && job["horizontal"] == true;
    let ends: &[(f64, f64, &str)] = match config {
        "bar" if on_x => &[(x0, y1, "0"), (x1, y1, "1")],
        "bar" => &[(x0, y1, "0"), (x0, y0, "1")],
        _ => &[(x0, y1, "0"), (x1, y1, "1"), (x0, y1, "0"), (x0, y0, "1")],
    };
    for (x, y, v) in ends {
        if w.session.get_pending_pixel().is_none() {
            w.canvas_click(*x, *y);
        }
        w.value_inputs[0] = (*v).into();
        w.confirm_value();
    }
    if let Some(c) = job["categories"].as_array() {
        let c: Vec<f64> = c.iter().filter_map(Value::as_f64).collect();
        for at in &c[..2] {
            let (x, y) = if on_x { (x0, *at) } else { (*at, y1) };
            w.canvas_click(x, y);
        }
        w.value_inputs[0] = c[2].to_string();
        w.confirm_value();
    }
    w.run_calibration();
    if !w.session.is_calibrated() {
        return Err(format!("not calibrated: {:?}, at {:?}", w.session.get_calibration_error(), w.session.get_current_step().map(|s| s.key)));
    }
    w.session.set_data_area(DataArea { x: x0, y: y0, width: x1 - x0, height: y1 - y0 });
    if let Some([a, b, c, d]) = corners(&job["legend"]) {
        w.set_mode(ToolMode::Legend);
        w.mark_legend(DataArea { x: a, y: b, width: c - a, height: d - b });
    }
    w.commit();
    w.run_now(RunKind::AutoExtract);
    let series: Vec<Value> = (0..w.session.series_count())
        .map(|i| {
            let d = &w.session.all_series()[i];
            let points: Vec<[f64; 2]> = d.all_points().iter().map(|p| [p.x, p.y]).collect();
            let id = w.session.found_line_id(i as i64);
            let markers = w.extraction.places.iter().find(|p| !p.markers.is_empty() && id.is_some_and(|id| p.line_ids.contains(&id))).map(|p| p.markers.clone());
            json!({ "name": d.name, "points": points, "markers": markers })
        })
        .collect();
    let img = w.image.clone().ok_or("no picture")?;
    let markers = w.extraction.inputs.readers.clone().and_then(|r| r.markers(&img).ok());
    let (of, look) = w.disagreements(&img, markers.as_deref());
    let check: Vec<Value> = look.odd.iter().map(|d| json!({ "series": of[d.series], "odd": format!("{:?}", d.odd), "at": d.at, "count": d.count })).collect();
    let places: Vec<String> = w.extraction.places.iter().map(|p| w.place_text(p)).collect();
    let seen: Vec<[f64; 4]> = markers.iter().flatten().map(|m| [m.x, m.y, m.width, m.score]).collect();
    let boxed = |v: &Value| corners(v).map(|[x0, y0, x1, y1]| plottracer_core::algorithms::find_lines::ink::Box { x0, y0, x1, y1 });
    let legend: Vec<_> = boxed(&job["legend"]).into_iter().collect();
    let shared = plottracer_engine::seen_markers::Shared {
        rgba: &img.rgba,
        width: img.width,
        height: img.height,
        paper: plottracer_core::algorithms::line_style::paper_colour(&img.rgba, img.width, img.height),
        region: boxed(&job["box"]).ok_or("no box")?,
        not_data: &legend,
        ink: [0.0; 3],
        other_inks: &[],
        samples: &[],
        other_samples: &[],
    };
    let stand = markers.as_ref().map(|m| plottracer_engine::seen_markers::a_scatter_plot(m, &shared));
    Ok(json!({ "stand": stand, "seen": seen, "series": series, "said": w.extraction.said.auto, "refused": w.calib.refusal, "places": places, "check": check, "unknown": look.unknown.len() }))
}
