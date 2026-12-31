//! The data extraction, legend and error bars tools on the sample figures: calibrated from each figure's truth file,
//! read as a user would press them, and held against that truth and against what today's app says for the same press
//! (`ui/__tests__/workspace.e2e.test.ts` and `websiteShots.e2e.test.ts`). The models are stood in for: these tests are
//! about what the tools do with what they are told.

mod driver;

use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use plottracer_app::error_bars_card::printed_kinds;
use plottracer_app::app::PlotTracerApp;
use plottracer_app::extraction::{FigureReaders, RunKind};
use plottracer_app::places::PlaceSort;
use plottracer_app::raster::Raster;
use plottracer_app::workspace::Workspace;
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_core::algorithms::find_lines::labels::RawRead;
use plottracer_core::model::export_precision::PrecisionMode;
use plottracer_engine::canvas_click_route::EyedropperTarget;
use plottracer_engine::canvas_view::image_to_screen;
use plottracer_engine::data_area::DataArea;
use plottracer_engine::image_edit::CropRect;
use plottracer_engine::legend_read::OcrWord;
use plottracer_engine::line_edits::LinePointRole;
use plottracer_engine::ocr_words_to_ticks::TickReading;
use plottracer_engine::picture_axes::Detection;
use plottracer_engine::seen_markers::SeenMarker;
use plottracer_engine::tool_mode::ToolMode;
use plottracer_models::reader::Band;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn truth(name: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(repo().join(format!("samples/{name}.truth.json"))).unwrap()).unwrap()
}

/// Walk the calibration with the truth file's own anchors, on a captured figure.
fn calibrate(w: &mut Workspace, name: &str, config: &str) -> Value {
    let t = truth(name);
    walk(w, &t);
    assert!(w.session.is_calibrated(), "{name}: {:?}", w.session.get_calibration_error());
    let anchors = &t["calibration"]["anchors"];
    let n = |v: &Value| v.as_f64().unwrap();
    if ["xy", "contour", "histogram"].contains(&config) {
        let at = |k: &str| (n(&anchors[k]["px"]), n(&anchors[k]["py"]));
        let ((x0, y0), (x1, _), (_, y1)) = (at("x1"), at("x2"), at("y2"));
        w.session.set_data_area(DataArea { x: x0, y: y1, width: x1 - x0, height: y0 - y1 });
    }
    w.commit();
    t
}

/// The anchors of a truth file, placed in the order asked for.
fn walk(w: &mut Workspace, t: &Value) {
    let anchors = &t["calibration"]["anchors"];
    let n = |v: &Value| v.as_f64().unwrap();
    for _ in 0..40 {
        let Some(step) = w.session.get_current_step() else { break };
        let a = &anchors[step.key.as_str()];
        assert!(a.is_object(), "no anchor for the step {}", step.key);
        if w.session.get_pending_pixel().is_none() {
            w.canvas_click(n(&a["px"]), n(&a["py"]));
        }
        if step.value_fields.is_empty() {
            continue;
        }
        for (i, f) in step.value_fields.iter().enumerate() {
            let v = if f.key == "name" { a["name"].as_str().unwrap_or("").to_string() } else { a["value"].to_string().trim_matches('"').to_string() };
            w.value_inputs[i] = v;
        }
        w.confirm_value();
    }
    w.run_calibration();
}

fn figure(name: &str, config: &str) -> (Workspace, Value) {
    let mut w = Workspace::default();
    w.change_type(config);
    w.open_image(Arc::new(Raster::open(&repo().join(format!("samples/{name}.png"))).unwrap()), format!("{name}.png"));
    w.canvas_size = (1200.0, 900.0);
    w.fit();
    w.capture_figure();
    let t = calibrate(&mut w, name, config);
    (w, t)
}

/// The models' answers, given in advance.
#[derive(Default)]
struct Told {
    words: Vec<(&'static str, [f64; 4])>,
    bars: Vec<[f64; 4]>,
    elements: Vec<Detection>,
    labels: Vec<&'static str>,
    seen: Vec<SeenMarker>,
    /// The marker model gives no answer.
    no_markers: bool,
    /// How much the figure looks like a scatter plot; no answer without.
    scatter: Option<f64>,
    /// How often the detector was asked, and how often the reader for a label.
    looked: std::sync::atomic::AtomicUsize,
    asked: std::sync::atomic::AtomicUsize,
}

impl FigureReaders for Told {
    fn elements(&self, _: &Raster) -> Result<Vec<Detection>, String> {
        self.looked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let bar = |b: &[f64; 4]| Detection { cls: "bar".into(), score: 0.9, r#box: IBox { x0: b[0], y0: b[1], x1: b[2], y1: b[3] } };
        Ok(self.elements.iter().cloned().chain(self.bars.iter().map(bar)).collect())
    }
    fn scatter(&self, _: &Raster) -> Result<f64, String> {
        self.scatter.ok_or_else(String::new)
    }
    fn words(&self, _: &Raster, part: &CropRect, whiten: bool) -> Result<Vec<OcrWord>, String> {
        let one_name = self.elements.iter().any(|d| d.cls == "legend_label" && (d.r#box.x0 - part.x).abs() < 5.0 && (d.r#box.y0 - part.y).abs() < 5.0);
        // the whole picture or the whole plot, for the numbers and the names printed in it
        let whole = part.width > 300.0 || part.height > 300.0;
        assert!(whiten || one_name || whole, "colored ink is taken away before a whole legend is read");
        let there = |b: &[f64; 4]| {
            let (x, y) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
            x >= part.x && x <= part.x + part.width && y >= part.y && y <= part.y + part.height
        };
        Ok(self.words.iter().filter(|(_, b)| there(b)).map(|(t, b)| OcrWord { text: t.to_string(), bbox: IBox { x0: b[0], y0: b[1], x1: b[2], y1: b[3] } }).collect())
    }
    fn markers(&self, _: &Raster) -> Result<Vec<SeenMarker>, String> {
        if self.no_markers { Err("the marker model did not start.".into()) } else { Ok(self.seen.clone()) }
    }
    fn names(&self, _: &Raster, _: Band) -> Result<Vec<TickReading>, String> {
        Ok(vec![])
    }
    fn label(&self, _: &Raster) -> Result<RawRead, String> {
        let n = self.asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(RawRead { text: self.labels.get(n).map(|t| t.to_string()), confidence: Some(0.95) })
    }
}

fn names_and_counts(w: &Workspace) -> Vec<(String, usize)> {
    w.session.get_dataset_infos().into_iter().map(|d| (d.name, d.point_count)).collect()
}

/// The truth curve's y at x, by straight lines between its points.
fn on_curve(points: &[Value], x: f64) -> Option<f64> {
    let p: Vec<(f64, f64)> = points.iter().map(|p| (p["x"].as_f64().unwrap(), p["y"].as_f64().unwrap())).collect();
    p.windows(2).find(|w| x >= w[0].0 && x <= w[1].0).map(|w| w[0].1 + (w[1].1 - w[0].1) * (x - w[0].0) / (w[1].0 - w[0].0).max(1e-12))
}

/// The worst miss of the active series from the truth curve, as a share of the axis.
fn worst(w: &Workspace, points: &[Value], range: f64) -> f64 {
    let mut miss: Vec<f64> = w
        .session
        .get_data_points()
        .iter()
        .filter_map(|p| p.data.as_ref().and_then(|d| on_curve(points, d[0]).map(|y| (d[1] - y).abs() / range)))
        .collect();
    miss.sort_by(f64::total_cmp);
    miss[(miss.len() * 95 / 100).min(miss.len() - 1)]
}

const DASHED_LEGEND: DataArea = DataArea { x: 720.0, y: 542.0, width: 149.0, height: 88.0 };

fn dashed_words() -> Vec<(&'static str, [f64; 4])> {
    vec![
        ("Formulation", [765.0, 548.0, 847.0, 561.0]),
        ("A", [852.0, 548.0, 862.0, 561.0]),
        ("Formulation", [765.0, 569.0, 847.0, 582.0]),
        ("B", [852.0, 569.0, 862.0, 582.0]),
        ("Formulation", [765.0, 590.0, 847.0, 603.0]),
        ("C", [852.0, 590.0, 862.0, 603.0]),
        ("Formulation", [765.0, 611.0, 847.0, 624.0]),
        ("D", [852.0, 611.0, 862.0, 624.0]),
    ]
}

#[test]
fn colour_trace_reads_every_marker_and_the_series_takes_its_ink() {
    let (mut w, t) = figure("scatter-crosslink-modulus", "xy");
    w.pick_extraction_tool(ToolMode::ColorTrace);
    let before = w.session.revision();
    let p = &t["series"][0]["points"];
    let first = (p[0]["x"].as_f64().unwrap(), p[0]["y"].as_f64().unwrap());
    let px = (77.53 + first.0 / 10.0 * (875.25 - 77.53), 636.72 - first.1 / 120.0 * (636.72 - 39.33));
    w.pick_trace_color(EyedropperTarget::Trace, px.0, px.1);
    assert_ne!(w.extraction.inputs.color, "#000000");
    assert!(w.session.revision() > before, "an empty series takes the picked color at once");
    w.run_now(RunKind::Trace);
    let n = p.as_array().unwrap().len();
    let got = w.session.get_data_points();
    assert!(got.len() >= n - 2 && got.len() <= n, "{} of {n}: {:?}", got.len(), w.extraction.said.info);
    assert!(w.extraction.said.info.as_deref().unwrap().starts_with("Placed"), "{:?}", w.extraction.said.info);
    w.undo();
    assert!(w.session.get_data_points().is_empty(), "one press, one undo");
}

#[test]
fn a_colour_that_is_no_colour_is_refused_by_name() {
    let (mut w, _) = figure("scatter-crosslink-modulus", "xy");
    w.type_color("teal".into());
    w.run_now(RunKind::Trace);
    assert_eq!(w.extraction.said.info.as_deref(), Some("\"teal\" is not a color - type a hex value such as #1f77b4, or use the eyedropper to pick the curve's own ink off the figure."));
    assert!(w.session.get_data_points().is_empty());
    w.run_now(RunKind::FindLines);
    assert_eq!(w.extraction.said.summary.as_deref(), Some("Pick the lines\u{2019} color first (Pick from image takes it off the figure)."));
}

#[test]
fn find_lines_reads_one_curve_and_a_second_press_replaces_it() {
    let (mut w, t) = figure("xy-stress-strain", "xy");
    w.pick_extraction_tool(ToolMode::FindLines);
    let y = |v: f64| 636.72 - v / 60.0 * (636.72 - 39.33);
    let x = |v: f64| 67.78 + v / 15.0 * (885.0 - 67.78);
    let p = &t["series"][0]["points"][8];
    w.pick_trace_color(EyedropperTarget::Trace, x(p["x"].as_f64().unwrap()), y(p["y"].as_f64().unwrap()));
    w.run_now(RunKind::FindLines);
    let said = w.extraction.said.summary.clone().unwrap();
    assert!(said.starts_with("1 line found, "), "{said}");
    assert!(said.ends_with("Undo removes the whole result."), "{said}");
    let once = names_and_counts(&w);
    assert_eq!(once.len(), 1);
    assert!(worst(&w, t["series"][0]["points"].as_array().unwrap(), 60.0) < 0.01);
    w.run_now(RunKind::FindLines);
    assert_eq!(names_and_counts(&w), once, "replaced, not doubled");
    w.undo();
    w.undo();
    assert_eq!(names_and_counts(&w)[0].1, 0);
    assert!(w.extraction.said.summary.is_none(), "an undo takes back what was said about it");
}

#[test]
fn find_this_line_adds_only_the_line_clicked() {
    let (mut w, t) = figure("xy-multiseries-modulus", "xy");
    w.mode = ToolMode::FindLines;
    let at = |s: usize, i: usize| {
        let p = &t["series"][s]["points"][i];
        (87.28 + p["x"].as_f64().unwrap() / 110.0 * (885.0 - 87.28), 636.72 - p["y"].as_f64().unwrap() / 3600.0 * (636.72 - 39.33))
    };
    for s in [1, 3] {
        let (a, b) = (at(s, 2), at(s, 3));
        w.eyedropper = Some(EyedropperTarget::FindOne);
        w.pick_trace_color(EyedropperTarget::FindOne, (a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        assert!(w.eyedropper.is_none());
        w.run_now(RunKind::FindOne([(a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0]));
        assert!(w.extraction.said.summary.as_deref().unwrap().starts_with("Found the line you clicked"), "{:?}", w.extraction.said.summary);
        assert!(worst(&w, t["series"][s]["points"].as_array().unwrap(), 3600.0) < 0.01);
    }
    assert_eq!(w.session.series_count(), 2, "the line found before stays");
    w.run_now(RunKind::FindOne([200.0, 600.0]));
    assert_eq!(w.extraction.said.summary.as_deref(), Some("No line runs through where you clicked. Press Find this line again and click on the line itself."));
    // split and joined again
    let n = names_and_counts(&w);
    w.cut_at(at(3, 4).0, at(3, 4).1);
    assert_eq!((w.session.series_count(), w.error.clone()), (3, None));
    w.cut_at(200.0, 600.0);
    assert!(w.error.as_deref().unwrap().starts_with("Click ON a line to cut it there."));
    w.undo();
    assert_eq!(names_and_counts(&w), n);
}

#[test]
fn auto_extract_reads_a_line_chart_with_no_legend() {
    let (mut w, t) = figure("xy-stress-strain", "xy");
    w.run_now(RunKind::AutoExtract);
    let said = w.extraction.said.auto.clone().unwrap_or_else(|| panic!("{:?}", w.calib.refusal));
    assert!(said[0].starts_with("Series 1: 1 line, ") && said[0].ends_with(" points"), "{said:?}");
    assert!(w.calib.refusal.is_none());
    assert_eq!(w.session.series_count(), 1);
    assert!(w.session.get_data_points().len() > 100);
    assert!(worst(&w, t["series"][0]["points"].as_array().unwrap(), 60.0) < 0.01);
}

#[test]
fn auto_extract_reads_four_colors_by_their_legend_in_one_undo_step() {
    let (mut w, t) = figure("xy-multiseries-modulus", "xy");
    let word = |t, y: f64| (t, [818.0, y - 6.0, 872.0, y + 6.0]);
    w.extraction.inputs.readers = Some(Arc::new(Told { words: vec![word("Blend A", 59.0), word("Blend B", 80.0), word("Blend C", 100.0), word("Blend D", 121.0)], ..Default::default() }));
    w.mark_legend(DataArea { x: 772.0, y: 45.0, width: 107.0, height: 89.0 });
    w.run_now(RunKind::AutoExtract);
    let said = w.extraction.said.auto.clone().unwrap_or_else(|| panic!("{:?}", w.calib.refusal));
    for (i, n) in ["A", "B", "C", "D"].iter().enumerate() {
        assert!(said[i].starts_with(&format!("Blend {n}: 1 line, ")), "{said:?}");
        w.session.set_active_dataset(i as i64);
        assert_eq!(w.session.all_series()[i].name, format!("Blend {n}"));
        assert!(worst(&w, t["series"][i]["points"].as_array().unwrap(), 3600.0) < 0.01);
    }
    // the website's own figure: nothing to check on it but its markers, which are the points it was drawn from
    let texts = w.extraction.places.iter().map(|p| w.place_text(p)).collect::<Vec<_>>();
    assert!(texts.len() == 4 && w.extraction.places.iter().all(|p| p.markers.len() == 9), "{texts:?}");
    for (p, s) in w.extraction.places.iter().zip(t["series"].as_array().unwrap()) {
        let drawn = s["points"].as_array().unwrap();
        assert_eq!(drawn.len(), 9);
        for d in drawn {
            let (x, y) = (d["x"].as_f64().unwrap(), d["y"].as_f64().unwrap());
            let on = |m: &[f64; 2]| w.session.get_axes().map(|a| a.pixel_to_data(m[0], m[1])).is_some_and(|v| (v[0] - x).abs() < 0.005 * 110.0 && (v[1] - y).abs() < 0.005 * 3600.0);
            assert!(p.markers.iter().any(on), "{} at {x}", s["name"]);
        }
    }
    let once = names_and_counts(&w);
    w.run_now(RunKind::AutoExtract);
    assert_eq!(names_and_counts(&w), once, "read again, each goes back into the series of its name");
    w.undo();
    w.undo();
    assert_eq!(names_and_counts(&w), [("Series 1".to_string(), 0)]);
}

#[test]
fn a_line_read_in_pieces_is_one_series_where_the_legend_names_it() {
    // the four curves with a strip gone from their middle, and in it an upright bar in the first one's ink
    let mut img = Raster::open(&repo().join("samples/xy-multiseries-modulus.png")).unwrap();
    let ink: [u8; 3] = [0x1f, 0x4e, 0x79];
    for y in 150..600 {
        for x in 430..530 {
            let bar = (479..482).contains(&x) && (300..400).contains(&y);
            img.rgba[(y * img.width + x) * 4..][..3].copy_from_slice(if bar { &ink } else { &[255; 3] });
        }
    }
    let (mut w, t) = figure("xy-multiseries-modulus", "xy");
    w.image = Some(Arc::new(img));
    let word = |t, y: f64| (t, [818.0, y - 6.0, 872.0, y + 6.0]);
    w.extraction.inputs.readers = Some(Arc::new(Told { words: vec![word("Blend A", 59.0), word("Blend B", 80.0), word("Blend C", 100.0), word("Blend D", 121.0)], ..Default::default() }));
    w.mark_legend(DataArea { x: 772.0, y: 45.0, width: 107.0, height: 89.0 });
    w.run_now(RunKind::AutoExtract);
    let said = w.extraction.said.auto.clone().unwrap();
    let names: Vec<String> = names_and_counts(&w).into_iter().map(|n| n.0).collect();
    assert_eq!(names, ["Blend A", "Blend A 2", "Blend B", "Blend C", "Blend D"], "{said:?}");
    assert!(said[0].starts_with("Blend A: 2 lines, ") && said[1].starts_with("Blend B: 1 line, "), "{said:?}");
    for (i, at) in [0, 2, 3, 4].into_iter().enumerate() {
        w.session.set_active_dataset(at);
        assert!(worst(&w, t["series"][i]["points"].as_array().unwrap(), 3600.0) < 0.05, "{i}");
        let across = w.session.get_line_points(at).unwrap().into_iter().filter(|p| p.x > 440.0 && p.x < 520.0).collect::<Vec<_>>();
        assert!(across.len() > 10 && across.iter().all(|p| p.role == Some(LinePointRole::Bridged)), "the step is marked as not measured");
    }
    // no place says a line stops where it no longer does
    assert!(!w.extraction.places.iter().any(|p| p.sort == PlaceSort::End && (p.at[0] - 480.0).abs() < 70.0 && w.place_text(p).contains("Blend B")), "{:?}", places(&w));
}

#[test]
fn a_solid_and_a_dashed_line_that_bend_where_they_meet_keep_their_own_halves() {
    // the solid one climbs to the meeting and runs level from it, the dashed one the other way round, so that
    // straight on at the meeting is the other line
    let mut img = Raster::open(&repo().join("samples/xy-dashed-release.png")).unwrap();
    const BLUE: [u8; 3] = [0x1f, 0x4e, 0x79];
    let mut dot = |x: usize, y: usize, c: [u8; 3]| (y..y + 3).for_each(|y| img.rgba[(y * img.width + x) * 4..][..3].copy_from_slice(&c));
    for y in (43..632).step_by(3) {
        (81..873).for_each(|x| dot(x, y, [255; 3]));
    }
    let climb = |x: usize| 500 - (x - 130) / 2;
    let meet = 410;
    let level = climb(meet);
    for x in 130..690 {
        let (solid, dashed) = if x < meet { (climb(x), level) } else { (level, climb(x)) };
        dot(x, solid, BLUE);
        if (x - 130) % 20 < 12 {
            dot(x, dashed, BLUE);
        }
    }
    for x in 720..780 {
        dot(x, 100, BLUE);
        if (x - 720) % 20 < 12 {
            dot(x, 130, BLUE);
        }
    }
    let (mut w, _) = figure("xy-dashed-release", "xy");
    w.image = Some(Arc::new(img));
    let word = |t, y: f64| (t, [790.0, y - 6.0, 850.0, y + 6.0]);
    w.extraction.inputs.readers = Some(Arc::new(Told { words: vec![word("Solid", 101.0), word("Dashed", 131.0)], ..Default::default() }));
    w.mark_legend(DataArea { x: 712.0, y: 88.0, width: 145.0, height: 56.0 });
    w.run_now(RunKind::AutoExtract);
    let said = w.extraction.said.auto.clone().unwrap_or_else(|| panic!("{:?}", w.calib.refusal));
    for (n, before, after) in [("Solid", true, false), ("Dashed", false, true)] {
        let at = w.session.all_series().iter().position(|d| d.name == n).unwrap_or_else(|| panic!("{n}: {said:?}"));
        let pts = w.session.get_line_points(at as i64).unwrap();
        for p in pts.iter().filter(|p| (p.x - meet as f64).abs() > 30.0) {
            let climbs = if p.x < meet as f64 { before } else { after };
            let want = if climbs { 500.0 - (p.x - 130.0) / 2.0 } else { level as f64 } + 1.0;
            assert!((p.y - want).abs() < 5.0, "{n} at {:.0},{:.0}, drawn at {want}: {said:?}", p.x, p.y);
        }
        assert!(pts.iter().any(|p| p.x < 200.0) && pts.iter().any(|p| p.x > 620.0), "{n} runs all the way: {said:?}");
    }
}

/// Two black lines, each with markers of its own color: the markers, which are the data, go to their own series.
#[test]
fn black_lines_with_markers_of_a_color_each_are_read_by_their_markers() {
    let mut img = Raster::open(&repo().join("samples/xy-dashed-release.png")).unwrap();
    let mut dot = |x: usize, y: usize, r: usize, c: [u8; 3]| (y - r..=y + r).for_each(|y| (x - r..=x + r).for_each(|x| img.rgba[(y * img.width + x) * 4..][..3].copy_from_slice(&c)));
    for y in (45..630).step_by(3) {
        (82..872).for_each(|x| dot(x, y, 1, [255; 3]));
    }
    let series = [("Leaf", [70, 115, 165], 200), ("Root", [175, 70, 68], 420)];
    for (i, (_, color, y)) in series.into_iter().enumerate() {
        (130..=690).for_each(|x| dot(x, y, 1, [0; 3]));
        (0..8).for_each(|k| dot(130 + 80 * k, y, 5, color));
        let y = 101 + 30 * i;
        (720..780).for_each(|x| dot(x, y, 1, [0; 3]));
        dot(750, y, 3, color);
    }
    let (mut w, _) = figure("xy-dashed-release", "xy");
    w.image = Some(Arc::new(img));
    let word = |t, y: f64| (t, [790.0, y - 6.0, 850.0, y + 6.0]);
    w.extraction.inputs.readers = Some(Arc::new(Told { words: vec![word("Leaf", 101.0), word("Root", 131.0)], ..Default::default() }));
    w.mark_legend(DataArea { x: 712.0, y: 88.0, width: 145.0, height: 56.0 });
    w.run_now(RunKind::AutoExtract);
    let said = w.extraction.said.auto.clone().unwrap_or_else(|| panic!("{:?}", w.calib.refusal));
    assert_eq!(names_and_counts(&w).into_iter().filter(|s| s.1 > 0).collect::<Vec<_>>(), [("Leaf".to_string(), 8), ("Root".to_string(), 8)], "{said:?}");
}

fn up(x: usize) -> usize {
    500 - (x - 130) / 2
}

fn down(x: usize) -> usize {
    220 + (x - 130) / 2
}

/// Two crossing black lines, full circles on the one and open squares on the other, as many journals print them.
/// `third`: full diamonds of a third entry, on no line. `no_markers`: the model fails.
fn marked_lines(third: bool, no_markers: bool) -> Workspace {
    let mut img = Raster::open(&repo().join("samples/xy-dashed-release.png")).unwrap();
    let mut dot = |x: usize, y: usize, r: usize, c: u8| (y - r..=y + r).for_each(|y| (x - r..=x + r).for_each(|x| img.rgba[(y * img.width + x) * 4..][..3].copy_from_slice(&[c; 3])));
    for y in (45..630).step_by(3) {
        (82..872).for_each(|x| dot(x, y, 1, 255));
    }
    let marker = |x: usize, y: usize, square: bool| {
        let (mut shape, mut fill) = ([0.0; 11], [0.0; 3]);
        (shape[square as usize], fill[square as usize]) = (1.0, 1.0);
        SeenMarker { x: x as f64, y: y as f64, width: 11.0, score: 0.9, shape, fill }
    };
    let mut seen = Vec::new();
    for (square, y_at) in [(false, &up as &dyn Fn(usize) -> usize), (true, &down)] {
        (130..=690).for_each(|x| dot(x, y_at(x), 1, 0));
        let sample = 101 + 30 * square as usize;
        (720..780).for_each(|x| dot(x, sample, 1, 0));
        for (x, y) in (0..8).map(|k| (130 + 80 * k, y_at(130 + 80 * k))).chain([(750, sample)]) {
            dot(x, y, 5, 0);
            if square {
                dot(x, y, 3, 255);
            }
            seen.push(marker(x, y, square));
        }
    }
    if third {
        for (x, y) in (0..6).map(|k| (170 + 80 * k, 560)).chain([(750, 161)]) {
            (0..=5).for_each(|r| (y - (5 - r)..=y + (5 - r)).for_each(|y| [x - r, x + r].into_iter().for_each(|x| dot(x, y, 0, 0))));
            let mut m = marker(x, y, false);
            m.shape = [0.0; 11];
            m.shape[4] = 1.0;
            seen.push(m);
        }
    }
    let (mut w, _) = figure("xy-dashed-release", "xy");
    w.image = Some(Arc::new(img));
    let word = |t, y: f64| (t, [790.0, y - 6.0, 850.0, y + 6.0]);
    let mut words = vec![word("Leaf", 101.0), word("Root", 131.0)];
    words.extend(third.then(|| word("Stem", 161.0)));
    w.extraction.inputs.readers = Some(Arc::new(Told { words, seen, no_markers, ..Default::default() }));
    w.mark_legend(DataArea { x: 712.0, y: 88.0, width: 145.0, height: if third { 86.0 } else { 56.0 } });
    w.run_now(RunKind::AutoExtract);
    w
}

fn with_points(w: &Workspace) -> Vec<(String, usize)> {
    names_and_counts(w).into_iter().filter(|s| s.1 > 0).collect()
}

#[test]
fn a_marker_only_entry_shares_the_ink_of_two_marked_lines() {
    let mut w = marked_lines(true, false);
    let said = w.extraction.said.auto.clone().unwrap();
    let all = [("Leaf".to_string(), 8), ("Root".to_string(), 8), ("Stem".to_string(), 6)];
    assert_eq!(with_points(&w), all, "{said:?}");
    assert!(!said.iter().any(|t| t.contains("not read")) && w.extraction.places.is_empty(), "{said:?}");
    w.run_now(RunKind::AutoExtract);
    assert_eq!(with_points(&w), all, "read again, nothing is read twice");
}

#[test]
fn a_marker_model_that_fails_is_said_in_the_report() {
    let said = marked_lines(false, true).extraction.said.auto.clone().unwrap();
    assert!(said.iter().any(|t| t == "The markers were not looked at (the marker model did not start): what has one color was told apart without them."), "{said:?}");
}

#[test]
fn auto_extract_twice_lists_each_place_once() {
    let mut w = marked_lines(false, true);
    let once = w.extraction.places.len();
    w.run_now(RunKind::AutoExtract);
    assert_eq!(w.extraction.places.len(), once);
}

#[test]
fn lines_in_one_ink_are_told_apart_by_the_markers_on_them() {
    let mut w = marked_lines(false, false);
    let said = w.extraction.said.auto.clone().unwrap_or_else(|| panic!("{:?}", w.calib.refusal));
    assert_eq!(names_and_counts(&w).into_iter().filter(|s| s.1 > 0).collect::<Vec<_>>(), [("Leaf".to_string(), 8), ("Root".to_string(), 8)], "{said:?}");
    for (name, y_at) in [("Leaf", &up as &dyn Fn(usize) -> usize), ("Root", &down)] {
        let d = w.session.all_series().iter().position(|d| d.name == name).unwrap();
        w.session.set_active_dataset(d as i64);
        assert!(w.session.get_data_points().iter().all(|p| (p.py - y_at(p.px as usize) as f64).abs() < 2.0), "{name}: {said:?}");
    }
    w.undo();
    assert_eq!(names_and_counts(&w).iter().map(|s| s.1).sum::<usize>(), 0, "one Undo takes it back");
}

#[test]
fn auto_extract_tells_four_dashed_lines_in_one_ink_apart() {
    let (mut w, t) = figure("xy-dashed-release", "xy");
    w.extraction.inputs.readers = Some(Arc::new(Told { words: dashed_words(), ..Default::default() }));
    w.mark_legend(DASHED_LEGEND);
    w.run_now(RunKind::AutoExtract);
    let said = w.extraction.said.auto.clone().unwrap_or_else(|| panic!("{:?}", w.calib.refusal));
    for (i, n) in ["A", "B", "C", "D"].iter().enumerate() {
        assert!(said[i].starts_with(&format!("Formulation {n}: 1 line")), "{said:?}");
        let at = w.session.all_series().iter().position(|d| d.name == format!("Formulation {n}")).unwrap();
        w.session.set_active_dataset(at as i64);
        let miss = worst(&w, t["series"][i]["points"].as_array().unwrap(), 100.0);
        assert!(miss < 0.02, "Formulation {n} is off by {miss}");
    }
    let once = names_and_counts(&w);
    w.run_now(RunKind::AutoExtract);
    let named = |v: &[(String, usize)]| v.iter().filter(|x| x.0.starts_with("Formulation")).cloned().collect::<Vec<_>>();
    assert_eq!(named(&names_and_counts(&w)).len(), named(&once).len(), "{:?}", names_and_counts(&w));
}

#[test]
fn auto_extract_without_a_reader_says_why_and_changes_nothing() {
    let (mut w, _) = figure("xy-dashed-release", "xy");
    w.mark_legend(DASHED_LEGEND);
    let was = w.session.revision();
    w.run_now(RunKind::AutoExtract);
    assert!(w.calib.refusal.as_deref().unwrap().starts_with("Reading text needs"), "{:?}", w.calib.refusal);
    assert_eq!((w.session.revision(), w.extraction.said.auto.clone()), (was, None));
}

#[test]
fn colour_trace_reads_each_bar_of_a_color_and_the_legend_swatch_is_held_back() {
    let (mut w, t) = figure("bar-grouped-viability", "bar");
    let told = Arc::new(Told::default());
    w.extraction.inputs.readers = Some(told.clone());
    w.type_color("#1f4e79".into());
    w.mode = ToolMode::ColorTrace;
    w.pick_trace_color(EyedropperTarget::Trace, 140.0, 600.0);
    w.run_now(RunKind::Trace);
    let said = w.extraction.said.info.clone().unwrap();
    assert_eq!(w.extraction.said.held_back.len(), 1, "{said}");
    let read = |w: &Workspace, s: usize| -> Vec<f64> { w.session.get_tuple_rows(Some(s)).iter().map(|r| r.cells.iter().flatten().fold(f64::MIN, |a, &b| a.max(b))).collect() };
    let near = |got: &[f64], s: usize| {
        let want: Vec<f64> = t["series"][s]["points"].as_array().unwrap().iter().map(|p| p["value"].as_f64().unwrap()).collect();
        assert_eq!(got.len(), want.len(), "{got:?} {want:?}");
        for (g, v) in got.iter().zip(&want) {
            assert!((g - v).abs() < 0.3, "{got:?} against {want:?}");
        }
    };
    near(&read(&w, 0), 0);
    // another color for the same series is offered a series of its own
    w.pick_trace_color(EyedropperTarget::Trace, 210.0, 600.0);
    assert!(w.tracing_a_new_color());
    w.trace_into_new_series();
    w.run_now(RunKind::Trace);
    assert_eq!(w.session.series_count(), 2);
    near(&read(&w, 1), 1);
    assert_eq!(told.looked.load(std::sync::atomic::Ordering::SeqCst), 1, "the detector is asked once for a picture");
    let bars = w.session.get_tuple_rows(Some(1)).len();
    w.add_held_back();
    assert_eq!((w.session.get_tuple_rows(Some(1)).len(), w.extraction.said.info.as_deref()), (bars + 1, Some("Added 1 held-back bar.")));
    w.undo();
    assert!(w.extraction.said.held_back.is_empty());
}

#[test]
fn auto_extract_reads_a_bar_chart_with_no_legend_from_the_detectors_bars() {
    let (mut w, t) = figure("bar-tensile-strength", "bar");
    // what the detector sees of this figure: its bars, from the truth's own values
    let (c1, c2) = (154.0, 809.0);
    let bars = t["series"][0]["points"].as_array().unwrap().iter().enumerate();
    let bars = bars.map(|(i, p)| {
        let x = c1 + (c2 - c1) * i as f64 / 5.0;
        [x - 40.0, 660.28 - p["value"].as_f64().unwrap() / 450.0 * (660.28 - 39.33), x + 40.0, 660.0]
    });
    w.extraction.inputs.readers = Some(Arc::new(Told { bars: bars.collect(), ..Default::default() }));
    w.run_now(RunKind::AutoExtract);
    let said = w.extraction.said.auto.clone().unwrap_or_else(|| panic!("{:?}", w.calib.refusal));
    assert_eq!(said[0], "Series 1: 6 bars", "{said:?}");
    assert_eq!(w.session.series_count(), 1);
    assert!(w.calib.refusal.is_none());
}

/// 3.8, bars: the third bar is missed by the detector, or is not there. The first is read off its color; the second is said,
/// with what to do if it is a zero.
#[test]
fn a_bar_the_detector_missed_is_read_and_a_category_with_none_is_said() {
    for drawn in [true, false] {
        let (mut w, t) = figure("bar-tensile-strength", "bar");
        let mut img = Raster::clone(w.image.as_ref().unwrap());
        if !drawn {
            for y in 45..659 {
                for x in 370..462 {
                    img.rgba[(y * img.width + x) * 4..][..3].fill(255);
                }
            }
        }
        w.image = Some(Arc::new(img));
        let bars = t["series"][0]["points"].as_array().unwrap().iter().enumerate().filter(|b| b.0 != 2);
        let bars = bars.map(|(i, p)| [114.0 + 131.0 * i as f64, 660.28 - p["value"].as_f64().unwrap() / 450.0 * (660.28 - 39.33), 194.0 + 131.0 * i as f64, 660.0]).collect();
        w.extraction.inputs.readers = Some(Arc::new(Told { bars, ..Default::default() }));
        w.run_now(RunKind::AutoExtract);
        let said = w.extraction.said.auto.clone().unwrap_or_else(|| panic!("{:?}", w.calib.refusal));
        assert_eq!(said[0], format!("Series 1: {} bars", if drawn { 6 } else { 5 }), "{said:?}");
        let none: Vec<_> = w.extraction.places.iter().filter(|p| w.place_text(p).starts_with("No bar was seen at Category 3.")).collect();
        assert_eq!(none.len(), usize::from(!drawn), "{:?}", places(&w));
        if let Some(place) = none.first() {
            let at = place.at;
            assert!((at[0] - 416.0).abs() < 2.0 && (at[1] - 660.28).abs() < 1.0, "{at:?}");
            // what it says to do does it
            for x in [at[0] - 20.0, at[0] + 20.0] {
                w.session.add_data_point(x, at[1]).unwrap();
            }
            let cells = w.session.get_bar_category_table().columns[0].cells[2].clone();
            assert!(cells[0].is_some_and(|v| v.abs() < 1e-6), "{cells:?}");
        }
    }
}

/// 3.8, bars: the number printed on a bar is its value, to its last digit, where it is what is drawn. Where it is not, the
/// bar keeps what is drawn and both are said; a zero printed where no bar is, is one; numbers of something else are none.
#[test]
fn the_numbers_printed_on_bars_are_their_values() {
    for case in ["agree", "one wrong", "a zero", "shares"] {
        let (mut w, t) = figure("bar-tensile-strength", "bar");
        let mut img = Raster::clone(w.image.as_ref().unwrap());
        if case == "a zero" {
            for y in 45..659 {
                for x in 370..462 {
                    img.rgba[(y * img.width + x) * 4..][..3].fill(255);
                }
            }
        }
        w.image = Some(Arc::new(img));
        let drawn: Vec<f64> = t["series"][0]["points"].as_array().unwrap().iter().map(|p| p["value"].as_f64().unwrap()).collect();
        let (mut told, mut printed) = (Told::default(), Vec::new());
        for (i, v) in drawn.iter().enumerate() {
            let (x, top) = (154.0 + 131.0 * i as f64, 660.28 - v / 450.0 * (660.28 - 39.33));
            let none = case == "a zero" && i == 2;
            if !none {
                told.bars.push([x - 40.0, top, x + 40.0, 660.0]);
            }
            let said = match (case, i) {
                ("one wrong", 1) => v + 60.0,
                ("a zero", 2) => 0.0,
                ("shares", _) => (10.0 * v / drawn.iter().sum::<f64>() * 100.0).round() / 10.0,
                _ => v + 0.3,
            };
            printed.push(said);
            let y = if none { 655.0 } else { top - 4.0 };
            told.words.push((said.to_string().leak(), [x - 15.0, y - 11.0, x + 15.0, y]));
        }
        w.extraction.inputs.readers = Some(Arc::new(told));
        w.run_now(RunKind::AutoExtract);
        let cells: Vec<f64> = w.session.get_bar_category_table().columns[0].cells.iter().map(|c| c[0].unwrap_or(f64::NAN)).collect();
        assert_eq!(cells.len(), 6, "{case}: {:?}", w.extraction.said.auto);
        for (i, v) in cells.iter().enumerate() {
            if case == "shares" || (case, i) == ("one wrong", 1) {
                assert!((v - drawn[i]).abs() < 2.0, "{case}: {cells:?} are what is drawn, {drawn:?}");
            } else {
                assert_eq!(*v, printed[i], "{case}");
            }
        }
        let said = places(&w);
        assert_eq!(said.len(), usize::from(case == "one wrong"), "{case}: {said:?}");
        if case == "one wrong" {
            assert!(said[0].starts_with("Category 2 is drawn as ") && said[0].ends_with(&format!(", and {} is printed on it.", printed[1])), "{said:?}");
        }
        if case == "agree" {
            // a bar whose value is typed, or that is moved by hand, is what it then is
            let of = |w: &Workspace| w.session.get_bar_category_table().columns[0].cells[0][0].unwrap();
            let end = w.session.get_tuple_rows(None)[0].points.iter().flatten().map(|p| (p.px, p.py)).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
            let at = (0..2).find(|&i| w.session.get_data_points()[i].py == end.1).unwrap() as i64;
            assert!(w.session.set_data_point_value(at, 0, 100.0));
            assert!((of(&w) - 100.0).abs() < 1.0, "{}", of(&w));
            w.session.set_bar_value(0, 0, 100.4);
            assert_eq!(of(&w), 100.4);
            w.session.update_data_point_pixel(at, end.0, end.1);
            assert!((of(&w) - drawn[0]).abs() < 2.0, "{}", of(&w));
        }
    }
}

/// 3.8, bars: those of a chart whose bars touch, each drawn a pixel or two over the mark between two names, are in the
/// category their middle is in.
#[test]
fn bars_that_touch_are_each_in_their_own_category() {
    let (mut w, _) = figure("bar-tensile-strength", "bar");
    let bars: Vec<_> = (0..6).map(|i| 154.0 + 131.0 * i as f64).map(|x| ((x - 67.0, 660.0), (x + 67.0, 300.0))).collect();
    w.session.add_bar_detect_boxes(&bars);
    let at: Vec<_> = w.session.get_tuple_rows(None).iter().map(|r| r.position).collect();
    assert_eq!(at, (1..=6).map(Some).collect::<Vec<_>>());
}

#[test]
fn a_shape_that_floats_in_the_bars_color_is_left_out_and_listed() {
    let (mut w, t) = figure("bar-tensile-strength", "bar");
    let mut img = Raster::clone(w.image.as_ref().unwrap());
    let ink: [u8; 4] = img.rgba[(600 * img.width + 154) * 4..][..4].try_into().unwrap();
    // as wide as a bar, so no legend swatch, between the first two of them and above both
    for y in 60..80 {
        for x in 184..256 {
            img.rgba[(y * img.width + x) * 4..][..4].copy_from_slice(&ink);
        }
    }
    w.image = Some(Arc::new(img));
    let bars = t["series"][0]["points"].as_array().unwrap().iter().enumerate();
    let mut bars: Vec<[f64; 4]> = bars.map(|(i, p)| [114.0 + 131.0 * i as f64, 660.28 - p["value"].as_f64().unwrap() / 450.0 * (660.28 - 39.33), 194.0 + 131.0 * i as f64, 660.0]).collect();
    bars.push([184.0, 60.0, 256.0, 80.0]);
    w.extraction.inputs.readers = Some(Arc::new(Told { bars, ..Default::default() }));
    w.run_now(RunKind::AutoExtract);
    let said = w.extraction.said.auto.clone().unwrap_or_else(|| panic!("{:?}", w.calib.refusal));
    assert_eq!(said[0], "Series 1: 6 bars", "{said:?}");
    let left: Vec<_> = w.extraction.places.iter().filter(|p| w.place_text(p).contains("left out")).collect();
    assert!(left.len() == 1 && (left[0].at[0] - 220.0).abs() < 2.0 && (left[0].at[1] - 70.0).abs() < 2.0, "{:?}", places(&w));
    w.undo();
    assert_eq!(names_and_counts(&w), [("Series 1".to_string(), 0)], "one step back is the whole read");
}

#[test]
fn colour_trace_on_a_spider_reads_each_axis_once() {
    let (mut w, t) = figure("spider-material-profile", "spider");
    w.mode = ToolMode::ColorTrace;
    let series = t["series"].as_array().unwrap();
    // the first series' ink, off its own first vertex
    let v = series[0]["points"][0]["value"].as_f64().unwrap();
    w.pick_trace_color(EyedropperTarget::Trace, 450.0, 362.17 - v / 120.0 * (362.17 - 134.82));
    w.run_now(RunKind::Trace);
    let read: Vec<Option<f64>> = w.session.get_tuple_rows(Some(0))[0].cells.clone();
    let placed = read.iter().flatten().count();
    assert!(placed == read.len() && placed >= 3, "{read:?} {:?}", w.extraction.said.info);
    for (i, got) in read.iter().enumerate() {
        let Some(got) = got else { continue };
        let (want, max) = (series[0]["points"][i]["value"].as_f64().unwrap(), t["axes"][i]["max"].as_f64().unwrap());
        assert!((got - want).abs() / max < 0.02, "axis {i}: {got} for {want}");
    }
}

#[test]
fn a_contours_labels_are_read_and_offered_and_the_unread_ones_listed() {
    let (mut w, t) = figure("contour-potential-energy", "contour");
    let told = Arc::new(Told { labels: vec!["3", "not a number"], ..Default::default() });
    w.extraction.inputs.readers = Some(told.clone());
    w.mode = ToolMode::FindLines;
    // any contour's ink
    let p = &t["series"][0]["points"][0];
    w.pick_trace_color(EyedropperTarget::Trace, 75.73 + p["x"].as_f64().unwrap() / 4.0 * (872.81 - 75.73), 633.64 - p["y"].as_f64().unwrap() / 3.0 * (633.64 - 39.33));
    w.run_now(RunKind::FindLines);
    let said = w.extraction.said.summary.clone().unwrap();
    assert!(said.contains("labels read on ") && said.contains(" - the read is offered beside each line's Level"), "{said}");
    assert!(w.session.series_count() >= t["series"].as_array().unwrap().len(), "{said}");
    assert!(told.asked.load(std::sync::atomic::Ordering::SeqCst) > 0);
    let reads = (0..w.session.series_count()).filter(|&i| w.session.get_label_read(i as i64).is_some()).count();
    assert!(reads > 0);
    assert!(w.extraction.places.iter().any(|p| w.place_text(p).ends_with("Type its level.")));
    // no level yet: the fill asks for two
    w.fill_levels();
    assert!(w.extraction.said.fill_notice.as_deref().unwrap().starts_with("Set at least two levels first"));
}

#[test]
fn a_colour_key_gives_each_line_found_its_level() {
    let base = repo().join("fixtures/algorithms/findLines/contour-coloured-key");
    let t: Value = serde_json::from_str(&std::fs::read_to_string(base.with_extension("truth.json")).unwrap()).unwrap();
    let mut w = Workspace::default();
    w.change_type("contour");
    w.open_image(Arc::new(Raster::open(&base.with_extension("png")).unwrap()), "key.png".into());
    w.canvas_size = (1200.0, 900.0);
    w.capture_figure();
    let a = |k: &str, f: &str| t["calibration"]["anchors"][k][f].as_f64().unwrap();
    w.set_axes_option("hasColourKey", "true");
    w.session.set_data_area(DataArea { x: a("x1", "px"), y: a("y2", "py"), width: a("x2", "px") - a("x1", "px"), height: a("x1", "py") - a("y2", "py") });
    let say = |w: &mut Workspace, v: f64| {
        w.value_inputs[0] = v.to_string();
        w.confirm_value();
    };
    w.canvas_click(a("x1", "px"), a("x1", "py"));
    say(&mut w, a("x1", "value"));
    w.canvas_click(a("x2", "px"), a("x2", "py"));
    say(&mut w, a("x2", "value"));
    say(&mut w, a("y1", "value"));
    w.canvas_click(a("y2", "px"), a("y2", "py"));
    say(&mut w, a("y2", "value"));
    w.canvas_click(761.0, 39.5);
    w.canvas_click(790.8, 636.7);
    w.canvas_click(775.9, 636.72);
    say(&mut w, 14.0);
    w.canvas_click(775.9, 93.64);
    say(&mut w, 34.0);
    w.run_calibration();
    assert!(w.session.is_calibrated(), "{:?} {:?}", w.session.get_calibration_error(), w.session.get_current_step().map(|s| s.key));
    let lines = t["lines"].as_array().unwrap();
    let l = lines.iter().filter(|l| l["level"].as_f64() == Some(24.0)).max_by_key(|l| l["points"].as_array().unwrap().len()).unwrap()["points"].as_array().unwrap();
    let m = &l[l.len() / 2];
    let sx = (a("x2", "px") - a("x1", "px")) / (a("x2", "value") - a("x1", "value"));
    let sy = (a("y2", "py") - a("y1", "py")) / (a("y2", "value") - a("y1", "value"));
    w.mode = ToolMode::FindLines;
    w.pick_trace_color(EyedropperTarget::Trace, a("x1", "px") + (m[0].as_f64().unwrap() - a("x1", "value")) * sx, a("y1", "py") + (m[1].as_f64().unwrap() - a("y1", "value")) * sy);
    w.run_now(RunKind::FindLines);
    let said = w.extraction.said.summary.clone().unwrap();
    assert!(said.contains("levels read off the color key on "), "{said}");
    let all: Vec<_> = (0..w.session.series_count()).map(|i| w.session.get_contour_level(i as i64).map(|l| l.value)).collect();
    let level = w.session.get_contour_level(w.session.get_active_dataset_index() as i64).unwrap_or_else(|| panic!("{all:?} {said} active {}", w.session.get_active_dataset_index()));
    // one pixel of this key is 0.037
    assert!((level.value - 24.0).abs() < 0.05, "{} {said}", level.value);
}

#[test]
fn find_error_bars_records_every_end_and_answers_auto_extracts_note() {
    let (mut w, t) = figure("errorbar-failure-time-asymmetric", "xy");
    w.run_now(RunKind::AutoExtract);
    let texts = |w: &Workspace| w.extraction.places.iter().map(|p| w.place_text(p)).collect::<Vec<_>>();
    assert!(texts(&w).iter().any(|t| t.contains("7 of its points have error bars, not read as data")), "{:?} {:?}", texts(&w), w.extraction.said.auto);
    w.mode = ToolMode::ErrorBars;
    w.find_error_bars();
    assert!(w.error_bars.notice.is_some(), "the name is asked for first");
    w.error_bars.base_name = "95% CI".into();
    w.find_error_bars();
    assert_eq!(w.error_bars.found, Some(vec![("Series 1: 14 error bar ends found.".to_string(), false)]));
    assert!(!texts(&w).iter().any(|t| t.contains("press Find error bars")), "{:?}", texts(&w));
    let columns = w.session.get_error_columns(0);
    let rows = w.session.get_error_rows(0, PrecisionMode::Full);
    assert_eq!(columns.len(), 2);
    for p in t["series"][0]["points"].as_array().unwrap() {
        let up = p["yUpper"].as_f64().unwrap();
        assert!(rows.iter().any(|r| r.iter().flatten().any(|v| (v - up).abs() < 12.0)), "{up} in {rows:?}");
    }
}

#[test]
fn a_cap_is_linked_by_a_drag_from_a_point_and_refused_without_a_name() {
    let (mut w, _) = figure("errorbar-failure-time-asymmetric", "xy");
    w.run_now(RunKind::AutoExtract);
    let p = w.session.get_data_points()[0].clone();
    w.mode = ToolMode::ErrorBars;
    w.link_cap((p.px, p.py), (p.px, p.py - 40.0));
    assert!(w.error_bars.notice.is_some());
    w.error_bars.base_name = "SD".into();
    w.link_cap((p.px, p.py), (p.px, p.py - 40.0));
    assert_eq!(w.error_bars.notice, None);
    assert_eq!(w.session.get_error_columns(0).len(), 2);
    w.undo();
    assert!(w.session.get_error_columns(0).is_empty());
}

#[test]
fn fill_a_region_and_guide_points() {
    let (mut w, t) = figure("xy-stress-strain", "xy");
    w.mode = ToolMode::SegmentFill;
    w.canvas_click(10.0, 10.0);
    assert!(w.extraction.fill_error.as_deref().unwrap().starts_with("That click is outside the data area."));
    let p = &t["series"][0]["points"][20];
    let px = |p: &Value| (67.78 + p["x"].as_f64().unwrap() / 15.0 * (885.0 - 67.78), 636.72 - p["y"].as_f64().unwrap() / 60.0 * (636.72 - 39.33));
    let (x, y) = px(p);
    w.canvas_click(x, y);
    assert_eq!(w.extraction.fill_error, None);
    assert!(worst(&w, t["series"][0]["points"].as_array().unwrap(), 60.0) < 0.01);
    w.undo();
    w.mode = ToolMode::Interpolate;
    for i in [4, 20, 40] {
        let (x, y) = px(&t["series"][0]["points"][i]);
        w.canvas_click(x, y);
    }
    assert!(w.session.get_data_points().len() > 3, "the curve is drawn through the guides");
    assert!(w.active_point.is_some());
}

#[test]
fn a_masked_area_is_left_out_of_a_trace_and_the_picture_is_not_changed() {
    let (mut w, t) = figure("scatter-crosslink-modulus", "xy");
    w.type_color("#1f4e79".into());
    let p = &t["series"][0]["points"][0];
    w.mode = ToolMode::ColorTrace;
    w.pick_trace_color(EyedropperTarget::Trace, 77.53 + p["x"].as_f64().unwrap() / 10.0 * (875.25 - 77.53), 636.72 - p["y"].as_f64().unwrap() / 120.0 * (636.72 - 39.33));
    w.run_now(RunKind::Trace);
    let all = w.session.get_data_points().len();
    w.undo();
    let picture = w.image.clone().unwrap();
    w.mask_area(DataArea { x: 77.0, y: 39.0, width: 400.0, height: 600.0 });
    w.run_now(RunKind::Trace);
    let some = w.session.get_data_points();
    assert!(!some.is_empty() && some.len() < all, "{} of {all}", some.len());
    assert!(some.iter().all(|p| p.px > 470.0));
    assert!(Arc::ptr_eq(&picture, w.image.as_ref().unwrap()));
}

#[test]
fn a_document_changed_during_a_run_keeps_the_change() {
    let (mut w, _) = figure("xy-stress-strain", "xy");
    w.type_color("#1f4e79".into());
    w.ask_run(RunKind::FindLines);
    w.follow_run(|| {});
    assert!(w.extraction.busy());
    w.mode = ToolMode::PlacePoint;
    w.canvas_click(300.0, 300.0);
    while w.extraction.busy() {
        w.follow_run(|| {});
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert_eq!(w.session.get_data_points().len(), 1);
    let said = w.extraction.said.summary.clone().unwrap();
    assert!(said.contains("so its result was dropped") || said.starts_with("No line"), "{said}");
}

// -------------------------------------------------------------------- the window

fn shot(h: &mut Harness<'_, PlotTracerApp>, name: &str) {
    let out = repo().join("target/screenshots");
    std::fs::create_dir_all(&out).unwrap();
    // to look at: a graphics card in software can take too long over it
    if let Ok(picture) = h.render() {
        picture.save(out.join(format!("{name}.png"))).unwrap();
    }
}

fn on_screen(h: &Harness<'_, PlotTracerApp>, x: f64, y: f64) -> egui::Pos2 {
    let (sx, sy) = image_to_screen(h.state().w.view, x, y);
    h.state().canvas_origin() + egui::vec2(sx as f32, sy as f32)
}

fn drag(h: &mut Harness<'_, PlotTracerApp>, from: (f64, f64), to: (f64, f64)) {
    let (a, b) = (on_screen(h, from.0, from.1), on_screen(h, to.0, to.1));
    h.hover_at(a);
    h.step();
    h.drag_at(a);
    h.step();
    for k in 1..=4 {
        h.hover_at(a + (b - a) * (k as f32 / 4.0));
        h.step();
    }
    h.drop_at(b);
    h.run_steps(3);
}

fn press(h: &mut Harness<'_, PlotTracerApp>, name: &str) {
    h.get_by_role_and_label(Role::Button, name).click();
    h.run_steps(4);
}

/// The last button of this name: a card's run button stands under the tool of the same words.
fn press_last(h: &mut Harness<'_, PlotTracerApp>, name: &str) {
    let at = h.query_all_by_role_and_label(Role::Button, name).map(|n| n.rect()).max_by(|a, b| a.top().total_cmp(&b.top())).unwrap().center();
    h.hover_at(at);
    h.step();
    h.drag_at(at);
    h.step();
    h.drop_at(at);
    h.run_steps(4);
}

fn wait(h: &mut Harness<'_, PlotTracerApp>) {
    for _ in 0..3000 {
        h.step();
        if !h.state().w.extraction.busy() {
            h.run_steps(4);
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the run did not end");
}

fn window(name: &str, config: &str) -> Harness<'static, PlotTracerApp> {
    let mut h = driver::on_gpu(Harness::builder().with_size(egui::vec2(1440.0, 940.0))).build_eframe(|cc| PlotTracerApp::new(cc));
    h.run_steps(3);
    let (w, _) = figure(name, config);
    h.state_mut().w = w;
    h.state_mut().w.fit_pending = true;
    h.run_steps(4);
    h
}

#[test]
fn the_legend_is_marked_and_every_series_read_from_what_is_on_screen() {
    let mut h = window("xy-dashed-release", "xy");
    h.state_mut().w.extraction.inputs.readers = Some(Arc::new(Told { words: dashed_words(), ..Default::default() }));
    press(&mut h, "Legend: mark it, detect it, or mask an area");
    press(&mut h, "Mark legend");
    h.get_by_label("Mark the legend: drag a box from one corner of it to the opposite corner.");
    shot(&mut h, "ex-01-legend-card");
    let l = DASHED_LEGEND;
    drag(&mut h, (l.x, l.y), (l.x + l.width, l.y + l.height));
    let marked = h.state().w.session.get_legend_region().expect("the drag marks the legend");
    assert!((marked.x - l.x).abs() < 2.0 && (marked.width - l.width).abs() < 3.0, "{marked:?}");
    shot(&mut h, "ex-02-legend-marked");
    press(&mut h, "Data extraction");
    press(&mut h, "Auto-extract all series");
    wait(&mut h);
    shot(&mut h, "ex-03-auto-extract");
    if std::env::var("NOPLACES").is_ok() {
        h.state_mut().w.extraction.places.clear();
        h.run_steps(4);
        shot(&mut h, "ex-03b");
    }
    let said = h.state().w.extraction.said.auto.clone().unwrap_or_else(|| panic!("{:?}", h.state().w.calib.refusal));
    assert_eq!(said.iter().filter(|t| t.starts_with("Formulation ")).count(), 4, "{said:?}");
    h.get_by_label(&said[0]);
}

#[test]
fn a_color_is_picked_off_the_figure_and_traced() {
    let mut h = window("bar-grouped-viability", "bar");
    press(&mut h, "Data extraction");
    let greyed = h.get_by_role_and_label(Role::Button, "Find lines");
    assert!(greyed.accesskit_node().is_disabled());
    press(&mut h, "Color trace");
    press(&mut h, "Pick from image");
    h.get_by_label("Pipette armed - click the curve on the image to sample the color to trace");
    shot(&mut h, "ex-04a-armed");
    press(&mut h, "Cancel");
    assert!(h.state().w.eyedropper.is_none());
    press(&mut h, "Pick from image");
    let at = on_screen(&h, 410.0, 600.0);
    h.hover_at(at);
    h.step();
    h.drag_at(at);
    h.step();
    h.drop_at(at);
    h.run_steps(4);
    shot(&mut h, "ex-04-color-trace");
    press(&mut h, "Trace");
    wait(&mut h);
    shot(&mut h, "ex-05-traced");
    assert_eq!(h.state().w.session.get_tuple_rows(None).len(), 4, "{:?}", h.state().w.extraction.said.info);
    press(&mut h, "Add it anyway");
    assert_eq!(h.state().w.session.get_tuple_rows(None).len(), 5);
}

#[test]
fn the_series_color_is_taken_off_the_figure() {
    let mut h = window("bar-grouped-viability", "bar");
    h.state_mut().w.eyedropper = Some(EyedropperTarget::Series);
    h.run_steps(2);
    let at = on_screen(&h, 410.0, 600.0);
    h.hover_at(at);
    h.step();
    h.drag_at(at);
    h.step();
    h.drop_at(at);
    h.run_steps(3);
    assert_eq!(h.state().w.session.get_dataset_infos()[0].color, [192.0, 57.0, 43.0]);
    assert!(h.state().w.eyedropper.is_none());
    h.state_mut().w.undo();
    assert_ne!(h.state().w.session.get_dataset_infos()[0].color, [192.0, 57.0, 43.0]);
}

#[test]
fn the_find_lines_card_runs_and_lists_what_it_was_unsure_of() {
    let mut h = window("contour-potential-energy", "contour");
    press(&mut h, "Data extraction");
    press(&mut h, "Find lines");
    shot(&mut h, "ex-06-find-lines");
    press_last(&mut h, "Find lines");
    wait(&mut h);
    shot(&mut h, "ex-07-found");
    assert!(h.state().w.extraction.said.summary.is_some());
}

#[test]
fn the_ring_fills_as_the_labels_are_read() {
    struct Slow;
    impl FigureReaders for Slow {
        fn names(&self, _: &Raster, _: Band) -> Result<Vec<TickReading>, String> {
            Ok(vec![])
        }
        fn elements(&self, _: &Raster) -> Result<Vec<Detection>, String> {
            Err(String::new())
        }
        fn words(&self, _: &Raster, _: &CropRect, _: bool) -> Result<Vec<OcrWord>, String> {
            Err(String::new())
        }
        fn label(&self, _: &Raster) -> Result<RawRead, String> {
            std::thread::sleep(std::time::Duration::from_millis(120));
            Ok(RawRead { text: Some("5".into()), confidence: Some(0.9) })
        }
    }
    let mut h = window("contour-potential-energy", "contour");
    h.state_mut().w.extraction.inputs.readers = Some(Arc::new(Slow));
    press(&mut h, "Data extraction");
    press(&mut h, "Find lines");
    h.get_by_label("Idle");
    press_last(&mut h, "Find lines");
    let (mut shares, mut worked) = (std::collections::BTreeSet::new(), false);
    for _ in 0..3000 {
        h.step();
        let e = &h.state().w.extraction;
        if !e.busy() {
            break;
        }
        shares.extend(e.share());
        if !worked && shares.len() > 3 && h.query_by_label("Working").is_some() {
            worked = true;
            shot(&mut h, "ex-06a-ring");
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(worked && shares.len() >= 3, "{shares:?}");
}

#[test]
fn with_label_reading_off_no_label_is_read_and_the_legend_is_left_out_of_the_lines() {
    let (mut w, _) = figure("contour-potential-energy", "contour");
    let told = Arc::new(Told::default());
    w.extraction.inputs.readers = Some(told.clone());
    w.extraction.inputs.read_contour_labels = false;
    w.type_color("#222222".into());
    w.run_now(RunKind::FindLines);
    assert_eq!(told.asked.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert!(w.extraction.said.summary.as_deref().unwrap().starts_with("7 lines found"));

    let (mut w, _) = figure("xy-multiseries-modulus", "xy");
    w.type_color("#1f4e79".into());
    w.run_now(RunKind::FindLines);
    let with_legend = w.session.series_count();
    w.undo();
    w.mark_legend(DataArea { x: 772.0, y: 45.0, width: 107.0, height: 89.0 });
    w.run_now(RunKind::FindLines);
    // the counts are `algorithms/findLines/lines.ts`'s own on this figure
    assert_eq!((with_legend, w.session.series_count()), (15, 2), "{:?}", w.extraction.said.summary);
}

#[test]
fn a_point_with_no_error_bar_found_is_warned_of_when_another_has_one() {
    let (mut w, _) = figure("xy-stress-strain", "xy");
    w.mode = ToolMode::PlacePoint;
    w.canvas_click(600.0, 500.0);
    w.canvas_click(300.0, 550.0);
    w.mode = ToolMode::ErrorBars;
    w.error_bars.base_name = "SD".into();
    w.link_cap((600.0, 500.0), (600.0, 460.0));
    w.find_error_bars();
    let found = w.error_bars.found.clone().unwrap();
    assert!(found[0].0.contains("could not be detected, listed in Places to check") && found[0].1, "{found:?}");
    let listed = |w: &Workspace| w.extraction.places.iter().map(|p| w.place_text(p)).collect::<Vec<_>>();
    let once = listed(&w);
    assert!(once.iter().any(|t| t.contains("could not be detected, though the figure has error bars")), "{once:?}");
    w.find_error_bars();
    assert_eq!(listed(&w), once, "replaced, not listed twice");
}

#[test]
fn error_bars_are_found_and_a_cap_is_dragged_out_of_a_point() {
    let mut h = window("errorbar-failure-time-asymmetric", "xy");
    h.state_mut().w.run_now(RunKind::AutoExtract);
    h.run_steps(3);
    press(&mut h, "Error bars (add to a traced series)");
    shot(&mut h, "ex-08-error-bars");
    h.get_by_role_and_label(Role::TextInput, "Name").click();
    h.run_steps(3);
    shot(&mut h, "ex-09-kinds");
    press(&mut h, "SEM  standard error of the mean");
    assert_eq!(h.state().w.error_bars.base_name, "SEM");
    press(&mut h, "Find error bars and bands");
    shot(&mut h, "ex-10-error-bars-found");
    assert_eq!(h.state().w.error_bars.found.as_ref().unwrap()[0].0, "Series 1: 14 error bar ends found.");
    h.state_mut().w.undo();
    h.run_steps(3);
    let p = h.state().w.session.get_data_points()[3].clone();
    drag(&mut h, (p.px, p.py), (p.px, p.py - 60.0));
    assert_eq!(h.state().w.session.get_error_columns(0).len(), 2, "{:?}", h.state().w.error_bars.notice);
}

#[test]
fn grouped_bars_read_again_go_back_into_the_series_of_their_names() {
    // what the detector sees of this figure: the bars two traces of it read
    let mut bars = Vec::new();
    for x in [140.0, 210.0] {
        let (mut w, _) = figure("bar-grouped-viability", "bar");
        w.mode = ToolMode::ColorTrace;
        w.pick_trace_color(EyedropperTarget::Trace, x, 600.0);
        w.run_now(RunKind::Trace);
        bars.extend(w.session.get_data_points().chunks(2).map(|c| [c[0].px.min(c[1].px), c[0].py.min(c[1].py), c[0].px.max(c[1].px), c[0].py.max(c[1].py)]));
    }
    let (mut w, _) = figure("bar-grouped-viability", "bar");
    w.extraction.inputs.readers = Some(Arc::new(Told { bars, ..Default::default() }));
    w.run_now(RunKind::AutoExtract);
    let read = |w: &Workspace| (0..w.session.series_count()).map(|i| w.session.get_tuple_rows(Some(i)).iter().map(|r| r.cells.clone()).collect::<Vec<_>>()).collect::<Vec<_>>();
    let once = read(&w);
    assert!(once.len() >= 2 && once.iter().all(|s| s.len() >= 4), "{once:?} {:?}", w.extraction.said.auto);
    // the first emptied and the second in hand: each is read into its own all the same
    w.session.set_active_dataset(0);
    w.session.clear_points();
    w.session.set_active_dataset(1);
    w.commit();
    w.run_now(RunKind::AutoExtract);
    assert_eq!(read(&w), once);
    // and what is said counts bars, not the corners they are recorded by
    assert!(w.extraction.said.auto.as_ref().unwrap()[0].contains(&format!("{} bars", once[0].len())), "{:?}", w.extraction.said.auto);
}

/// Red and a second ink on white, each drawing two lines that cross once: every crossing is a place to check.
fn crossings(second: [u8; 3]) -> Workspace {
    let (width, height) = (900usize, 600usize);
    let mut rgba = vec![255u8; width * height * 4];
    let mut line = |a: (f64, f64), b: (f64, f64), c: [u8; 3]| {
        for i in 0..=4000 {
            let t = i as f64 / 4000.0;
            let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            for d in -1..=1i64 {
                let at = ((y as i64 + d) as usize * width + x as usize) * 4;
                rgba[at..at + 3].copy_from_slice(&c);
            }
        }
    };
    let (red, blue) = ([200, 30, 30], second);
    line((80.0, 60.0), (820.0, 250.0), red);
    line((80.0, 250.0), (820.0, 60.0), red);
    line((80.0, 340.0), (820.0, 530.0), blue);
    line((80.0, 530.0), (820.0, 340.0), blue);
    let mut w = Workspace::default();
    w.change_type("xy");
    w.open_image(Arc::new(Raster { rgba, width, height }), "crossings.png".into());
    w.canvas_size = (1200.0, 900.0);
    w.fit();
    w.capture_figure();
    while let Some(step) = w.session.get_current_step() {
        let (x, y, v) = match step.key.as_str() {
            "x1" => (60.0, 560.0, "0"),
            "x2" => (840.0, 560.0, "10"),
            "y1" => (60.0, 560.0, "0"),
            _ => (60.0, 40.0, "10"),
        };
        if w.session.get_pending_pixel().is_none() {
            w.canvas_click(x, y);
        }
        w.value_inputs[0] = v.into();
        w.confirm_value();
    }
    w.session.set_data_area(DataArea { x: 60.0, y: 40.0, width: 780.0, height: 520.0 });
    w.commit();
    w
}

#[test]
fn the_places_of_every_ink_are_listed_and_a_line_picked_alone_brings_only_its_own() {
    let mut w = crossings([30, 60, 200]);
    if !w.session.is_calibrated() {
        w.run_calibration();
    }
    assert!(w.session.is_calibrated(), "{:?}", w.session.get_calibration_error());
    w.run_now(RunKind::AutoExtract);
    let listed = |w: &Workspace| w.extraction.places.iter().map(|p| w.place_text(p)).collect::<Vec<_>>();
    let all = listed(&w);
    assert_eq!(all.len(), 2, "{all:?}");
    assert!(all[0].contains("Series 1") && all[1].contains("Series 2"), "{all:?}");
    // read again, every line is back under its name
    let named = |w: &Workspace| {
        let mut n = names_and_counts(w);
        n.sort();
        n
    };
    let once = named(&w);
    assert_eq!(once.len(), 4);
    w.run_now(RunKind::AutoExtract);
    assert_eq!((named(&w), listed(&w)), (once, all));
    // all four lines in one ink, and one of them picked: the other pair's crossing is not its own
    let mut w = crossings([200, 30, 30]);
    if !w.session.is_calibrated() {
        w.run_calibration();
    }
    w.mode = ToolMode::FindLines;
    w.pick_trace_color(EyedropperTarget::FindOne, 200.0, 90.0 + 0.8);
    w.run_now(RunKind::FindOne([200.0, 90.8]));
    assert!(w.extraction.said.summary.as_deref().unwrap().starts_with("Found the line you clicked"), "{:?}", w.extraction.said.summary);
    assert_eq!(listed(&w).len(), 1, "{:?}", listed(&w));
}

#[test]
fn a_category_with_no_bar_is_named_whichever_way_the_categories_were_counted() {
    for turned in [false, true] {
        let mut w = Workspace::default();
        w.change_type("bar");
        w.open_image(Arc::new(Raster::open(&repo().join("samples/bar-grouped-missing-assay.png")).unwrap()), "missing.png".into());
        w.canvas_size = (1200.0, 900.0);
        w.fit();
        w.capture_figure();
        let mut t = truth("bar-grouped-missing-assay");
        let k = &mut t["calibration"]["anchors"];
        if turned {
            for f in ["px", "py"] {
                let (a, b) = (k["c1"][f].clone(), k["c2"][f].clone());
                (k["c1"][f], k["c2"][f]) = (b, a);
            }
        }
        walk(&mut w, &t);
        w.commit();
        assert!(w.session.is_calibrated());
        let names = ["Buffer", "Glucose", "Lactose", "Sucrose", "Maltose"];
        for (i, n) in names.iter().enumerate() {
            w.session.rename_category(if turned { 4 - i } else { i } as f64, n);
        }
        // the first series has no bar at Lactose, and Glucose's is masked
        w.mask_area(DataArea { x: 250.0, y: 39.0, width: 145.0, height: 640.0 });
        w.mode = ToolMode::ColorTrace;
        w.pick_trace_color(EyedropperTarget::Trace, 145.0, 640.0);
        w.run_now(RunKind::Trace);
        let said = w.extraction.said.info.clone().unwrap();
        assert!(said.contains("no bar found for 2 categories: ") && said.contains("Glucose") && said.contains("Lactose"), "{turned} {said}");
    }
}

/// David, 2026-12-23: a figure without a single error bar gave 16 places to check, all saying so.
#[test]
fn a_figure_without_error_bars_is_told_so_once() {
    let (mut w, _) = figure("bar-grouped-viability", "bar");
    w.extraction.inputs.readers = Some(Arc::new(Told::default()));
    w.mode = ToolMode::ColorTrace;
    w.pick_trace_color(EyedropperTarget::Trace, 140.0, 600.0);
    w.run_now(RunKind::Trace);
    w.pick_trace_color(EyedropperTarget::Trace, 210.0, 600.0);
    w.trace_into_new_series();
    w.run_now(RunKind::Trace);
    assert_eq!(w.session.get_dataset_infos().iter().filter(|d| d.point_count > 0).count(), 2);
    let before = w.extraction.places.len();
    w.mode = ToolMode::ErrorBars;
    w.error_bars.base_name = "SD".into();
    w.find_error_bars();
    let found = w.error_bars.found.clone().unwrap();
    assert_eq!(found, [("No error bars or bands found on this figure. If it has some, drag from a data point out to its error cap.".to_string(), false)]);
    assert_eq!(w.extraction.places.len(), before, "{:?}", w.extraction.places.iter().map(|p| w.place_text(p)).collect::<Vec<_>>());
}

/// Bars often have only their upper half drawn: that is the figure's way, not a fault at every point.
#[test]
fn a_side_no_point_has_is_said_once_and_a_single_gap_is_listed() {
    let run = |keep_lower_of: Option<usize>| {
        let (mut w, _) = figure("errorbar-failure-time-asymmetric", "xy");
        w.run_now(RunKind::AutoExtract);
        let points: Vec<(f64, f64)> = w.session.get_data_points().iter().map(|p| (p.px, p.py)).collect();
        assert_eq!(points.len(), 7);
        let mut img = (*w.image.clone().unwrap()).clone();
        let mut rgba = img.rgba.to_vec();
        for (i, (x, y)) in points.iter().enumerate() {
            // one point loses its upper bar where the lower ones are all kept, or every point its lower one
            let rows = match keep_lower_of {
                None => (*y as usize + 7)..(*y as usize + 160).min(img.height),
                Some(only) if only == i => (*y as usize).saturating_sub(170)..*y as usize - 5,
                Some(_) => 0..0,
            };
            for yy in rows {
                for xx in (*x as usize - 12)..(*x as usize + 13) {
                    rgba[(yy * img.width + xx) * 4..][..4].copy_from_slice(&[255; 4]);
                }
            }
        }
        img.rgba = rgba.into();
        w.image = Some(img.into());
        w.mode = ToolMode::ErrorBars;
        w.error_bars.base_name = "CI".into();
        w.find_error_bars();
        let places: Vec<String> = w.extraction.places.iter().map(|p| w.place_text(p)).collect();
        (w.error_bars.found.clone().unwrap(), places)
    };
    let (found, places) = run(None);
    assert_eq!(found, [("Series 1: 7 error bar ends found; no lower ones on any point.".to_string(), false)], "{places:?}");
    assert!(places.is_empty(), "{places:?}");
    let (found, places) = run(Some(2));
    assert_eq!(found, [("Series 1: 13 error bar ends found; 1 could not be detected, listed in Places to check.".to_string(), true)]);
    assert!(places.len() == 1 && places[0].contains("the upper error bar here could not be detected"), "{places:?}");
}

/// Lines drawn through markers: the list says so, and one press makes the markers the points.
#[test]
fn the_markers_on_a_line_are_offered_and_kept_as_its_points() {
    let base = repo().join("fixtures/algorithms/markers/line-mpl-solid-filled4");
    let t: Value = serde_json::from_str(&std::fs::read_to_string(base.with_extension("json")).unwrap()).unwrap();
    let n = |v: &Value| v.as_f64().unwrap();
    let mut h = driver::on_gpu(Harness::builder().with_size(egui::vec2(1440.0, 940.0))).build_eframe(|cc| PlotTracerApp::new(cc));
    h.run_steps(3);
    {
        let w = &mut h.state_mut().w;
        w.change_type("xy");
        w.open_image(Arc::new(Raster::open(&base.with_extension("png")).unwrap()), "markers.png".into());
        w.canvas_size = (1000.0, 800.0);
        w.fit();
        w.capture_figure();
        let b: Vec<f64> = t["box"].as_array().unwrap().iter().map(n).collect();
        for (x, y, v) in [(b[0], b[3], "0"), (b[2], b[3], "10"), (b[0], b[3], "0"), (b[0], b[1], "10")] {
            if w.session.get_pending_pixel().is_none() {
                w.canvas_click(x, y);
            }
            w.value_inputs[0] = v.into();
            w.confirm_value();
        }
        w.run_calibration();
        assert!(w.session.is_calibrated(), "{:?}", w.session.get_current_step().map(|s| s.key));
        w.session.set_data_area(DataArea { x: b[0], y: b[1], width: b[2] - b[0], height: b[3] - b[1] });
        let l: Vec<f64> = t["legend"].as_array().unwrap().iter().map(n).collect();
        w.set_mode(ToolMode::Legend);
        w.mark_legend(DataArea { x: l[0], y: l[1], width: l[2] - l[0], height: l[3] - l[1] });
        w.commit();
        w.type_color("#000000".into());
        w.fit_pending = true;
    }
    h.run_steps(4);
    press(&mut h, "Data extraction");
    press(&mut h, "Find lines");
    press_last(&mut h, "Find lines");
    wait(&mut h);
    shot(&mut h, "markers-offered");
    let w = &h.state().w;
    let offered: Vec<(usize, String)> = w.extraction.places.iter().filter(|p| !p.markers.is_empty()).map(|p| (p.markers.len(), w.place_text(p))).collect();
    assert_eq!(offered.len(), 4, "{offered:?}");
    assert!(offered.iter().all(|(n, t)| (*n == 11 || *n == 9) && t.ends_with(&format!(" has {n} markers drawn on it, which often are the measured data."))), "{offered:?}");
    let dense = names_and_counts(w);
    h.query_all_by_role_and_label(Role::Button, "Keep only the markers").next().unwrap().click();
    h.run_steps(4);
    shot(&mut h, "markers-kept");
    let w = &mut h.state_mut().w;
    assert_eq!(w.extraction.places.iter().filter(|p| !p.markers.is_empty()).count(), 3);
    let kept: Vec<(String, usize)> = names_and_counts(w).into_iter().filter(|c| !dense.contains(c)).collect();
    assert!(kept.len() == 1 && (kept[0].1 == 11 || kept[0].1 == 9), "{kept:?} {dense:?}");
    let one = names_and_counts(w);
    press(&mut h, "Keep only the markers of all 3 lines");
    let w = &mut h.state_mut().w;
    assert!(w.extraction.places.iter().all(|p| p.markers.is_empty()));
    assert_eq!(names_and_counts(w).iter().filter(|c| !dense.contains(c)).count(), 4);
    w.undo();
    assert_eq!(names_and_counts(w), one, "one step back is all three as they were");
    w.undo();
    assert_eq!(names_and_counts(w), dense, "and one more the first");
}

type Paint = fn(usize, usize) -> u8;
const WHITE: Paint = |_, _| 255;
const HATCHED: Paint = |x, y| if (x + y) % 6 < 2 { 0 } else { 255 };
const GRAY: Paint = |_, _| 128;
const NEARLY_GRAY: Paint = |_, _| 130;

/// The bar sample's axes with other bars on them: six categories, a bar of each fill in each, outlined, and a legend
/// above them of a title and a name (on two lines the first) beside each fill's swatch. `unseen` is a swatch the
/// detector misses. Series k's bar i ends at the value 100 + 40 i + 10 k.
fn bars_by_fill(fills: &[Paint], names: &[&'static str], unseen: Option<usize>) -> Workspace {
    let (width, height) = (900, 700);
    let mut img = Raster { rgba: vec![255; width * height * 4], width, height };
    let mut drawn = |b: [f64; 4], fill: Paint| {
        let [x0, y0, x1, y1] = b.map(|v| v as usize);
        for y in y0..y1 {
            for x in x0..x1 {
                let rim = x == x0 || y == y0 || x + 1 == x1 || y + 1 == y1;
                img.rgba[(y * width + x) * 4..][..3].fill(if rim { 0 } else { fill(x, y) });
            }
        }
        b
    };
    let part = |cls: &str, b: [f64; 4]| Detection { cls: cls.into(), score: 0.9, r#box: IBox { x0: b[0], y0: b[1], x1: b[2], y1: b[3] } };
    let mut told = Told { words: vec![("Group", [400.0, 40.0, 440.0, 52.0])], elements: vec![part("legend_label", [400.0, 40.0, 440.0, 52.0])], ..Default::default() };
    for (k, fill) in fills.iter().enumerate() {
        for i in 0..6 {
            let (x, value) = (154.0 + 131.0 * i as f64 - 45.0 + 30.0 * k as f64, 100.0 + 40.0 * i as f64 + 10.0 * k as f64);
            let [x0, y0, x1, y1] = drawn([x, (660.28 - value / 450.0 * (660.28 - 39.33)).round(), x + 26.0, 660.0], *fill);
            // the detector's edges are loose: past the axis, and once short of it
            told.bars.push([x0, y0, x1, if (k, i) == (1, 2) { y1 - 9.0 } else { y1 + 4.0 }]);
        }
        if let Some(name) = names.get(k) {
            let y = 60.0 + 36.0 * k as f64;
            let swatch = drawn([400.0, y + 4.0, 420.0, y + 18.0], *fill);
            if unseen != Some(k) {
                told.elements.push(part("legend_marker", swatch));
            }
            told.words.push((name, [430.0, y, 480.0, y + 11.0]));
            if k == 0 {
                told.words.push(("of all", [430.0, y + 12.0, 460.0, y + 23.0]));
            }
            told.elements.push(part("legend_label", [430.0, y, 480.0, y + 23.0]));
        }
    }
    let mut w = Workspace::default();
    w.change_type("bar");
    w.open_image(Arc::new(img), "bars.png".into());
    w.canvas_size = (1200.0, 900.0);
    w.fit();
    w.capture_figure();
    calibrate(&mut w, "bar-tensile-strength", "bar");
    w.extraction.inputs.readers = Some(Arc::new(told));
    if !names.is_empty() {
        w.mark_legend(DataArea { x: 395.0, y: 35.0, width: 95.0, height: 25.0 + 36.0 * names.len() as f64 });
    }
    w.run_now(RunKind::AutoExtract);
    w
}

fn places(w: &Workspace) -> Vec<String> {
    w.extraction.places.iter().map(|p| w.place_text(p)).collect()
}

/// Every bar of this series is at its own value, to a pixel or two.
fn is_series(w: &mut Workspace, series: usize, k: usize) {
    w.session.set_active_dataset(series as i64);
    let mut ends: Vec<f64> = w.session.get_data_points().chunks(2).map(|c| 450.0 * (660.28 - c[0].py.min(c[1].py)) / (660.28 - 39.33)).collect();
    ends.sort_by(f64::total_cmp);
    assert_eq!(ends.len(), 6, "{:?}", w.extraction.said.auto);
    for (i, v) in ends.iter().enumerate() {
        assert!((v - (100.0 + 40.0 * i as f64 + 10.0 * k as f64)).abs() < 2.0, "series {series}: {ends:?}");
    }
}

#[test]
fn bars_no_color_tells_apart_are_read_by_their_fill() {
    for unseen in [None, Some(1)] {
        let mut w = bars_by_fill(&[WHITE, HATCHED, GRAY], &["Mean", "Best", "Worst"], unseen);
        let names: Vec<String> = names_and_counts(&w).into_iter().map(|n| n.0).collect();
        assert_eq!(names, ["Mean of all", "Best", "Worst"], "a name on two lines is one, and the title none");
        (0..3).for_each(|k| is_series(&mut w, k, k));
        assert!(w.extraction.places.is_empty(), "{:?}", places(&w));
    }
}

/// 3.8, bars: a white bar is a bar, and with no legend white, hatched and gray ones are three series.
#[test]
fn white_and_hatched_bars_with_no_legend_are_series_of_their_own() {
    let mut w = bars_by_fill(&[WHITE], &[], None);
    assert_eq!(names_and_counts(&w), [("Series 1".to_string(), 12)], "{:?} {:?}", w.extraction.said.auto, w.calib.refusal);
    is_series(&mut w, 0, 0);
    let mut w = bars_by_fill(&[WHITE, HATCHED, GRAY], &[], None);
    assert_eq!(w.session.series_count(), 3, "{:?}", w.extraction.said.auto);
    (0..3).for_each(|k| is_series(&mut w, k, k));
    let once = names_and_counts(&w);
    w.run_now(RunKind::AutoExtract);
    assert_eq!(names_and_counts(&w), once, "read again, each goes back into its own series");
}

#[test]
fn a_bar_the_detector_draws_past_the_baseline_ends_at_it() {
    let mut w = bars_by_fill(&[WHITE, HATCHED, GRAY], &["Mean", "Best", "Worst"], None);
    for k in 0..3 {
        w.session.set_active_dataset(k);
        let feet: Vec<f64> = w.session.get_data_points().chunks(2).map(|c| c[0].py.max(c[1].py)).collect();
        for (i, foot) in feet.iter().enumerate() {
            // one that stops short is not moved: what it does not reach is for the table's note to say
            let want = if (k, i) == (1, 2) { 651.0 } else { 660.28 };
            assert!((foot - want).abs() < 0.01, "series {k}, bar {i}: {feet:?}");
        }
    }
}

#[test]
fn bars_that_could_be_two_entries_or_are_none_are_listed() {
    let w = bars_by_fill(&[WHITE, GRAY, NEARLY_GRAY], &["Mean", "Best", "Worst"], None);
    assert!(places(&w).iter().any(|t| t.contains("could as well be") && t.contains("Move selected to")), "{:?}", places(&w));
    let mut w = bars_by_fill(&[WHITE, |_, _| 230, |_, _| 20], &["Mean", "Best"], None);
    is_series(&mut w, 0, 0);
    is_series(&mut w, 1, 1);
    assert!(places(&w).iter().any(|t| t.starts_with("6 bars, this one among them, are filled as no legend entry is")), "{:?}", places(&w));
}

#[test]
fn a_name_already_given_still_shows_every_kind_of_error_bar_with_what_it_stands_for() {
    let mut h = window("errorbar-failure-time-asymmetric", "xy");
    h.state_mut().w.run_now(RunKind::AutoExtract);
    h.run_steps(3);
    press(&mut h, "Error bars (add to a traced series)");
    h.state_mut().w.error_bars.base_name = "SD".into();
    h.state_mut().w.error_bars.printed = printed_kinds("Time to failure vs. applied stress (95% CI)");
    h.run_steps(3);
    press(&mut h, "Kinds of error bars");
    shot(&mut h, "ex-11-kinds-from-the-arrow");
    for kind in ["SD  standard deviation", "SEM  standard error of the mean", "range  lowest to highest value"] {
        h.get_by_role_and_label(Role::Button, kind);
    }
    press(&mut h, "95% CI  95% confidence interval\nprinted in the figure");
    assert_eq!(h.state().w.error_bars.base_name, "95% CI");
    assert!(h.query_by_role_and_label(Role::Button, "SD  standard deviation").is_none(), "picking one closes the list");
}

#[test]
fn the_kind_of_error_a_figure_prints_is_recognized_and_other_words_are_not() {
    let kinds = |t: &str| printed_kinds(t).into_iter().map(|k| k.0).collect::<Vec<_>>();
    for (text, want) in [
        ("Time to failure vs. applied stress (95% CI)", vec!["95% CI"]),
        ("Coefficient on Yield (showing 90 % confidence intervals)", vec!["90% CI"]),
        ("Mean abundance \u{b1} SE", vec!["SE"]),
        ("Bias or SD of differences", vec!["SD"]),
        ("Standard Deviation (N = 2, 3, 4)", vec!["SD"]),
        ("mean \u{b1} S.D.", vec!["SD"]),
        ("standard error of the mean", vec!["SEM"]),
        ("Median(IQR) whiskers: inter-quartile range", vec!["IQR"]),
        ("mean (SD), 95% CI", vec!["SD", "95% CI"]),
        ("SeM- CusF, sem-5, Call Rate: 97.83%, Auto Confidence: 95.54, Range (km), 95% of cities", vec![]),
    ] {
        assert_eq!(kinds(text), want, "{text}");
    }
}

/// The title of this figure says "(95% CI)": the card reads it by itself, and offers it first, picking nothing.
#[test]
fn the_error_bars_card_offers_the_kind_the_figure_prints() {
    let mut h = window("errorbar-failure-time-asymmetric", "xy");
    h.state_mut().use_models(plottracer_models::Models::new(plottracer_models::reader::ModelDirs::find(), None));
    h.state_mut().w.mode = ToolMode::ErrorBars;
    for _ in 0..600 {
        h.run_steps(1);
        if !h.state().w.error_bars.printed.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert_eq!(h.state().w.error_bars.printed, [("95% CI".to_string(), "95% confidence interval".to_string())]);
    assert_eq!(h.state().w.error_bars.base_name, "");
}

/// Blue markers of a scatter plot with no legend, with a frame round them and a line in the same ink; or joined by a line.
fn scatter_in_a_frame(joined: bool) -> Workspace {
    let mut img = Raster::open(&repo().join("samples/xy-dashed-release.png")).unwrap();
    let mut dot = |x: usize, y: usize, r: usize, c: [u8; 3]| (y - r..=y + r).for_each(|y| (x - r..=x + r).for_each(|x| img.rgba[(y * img.width + x) * 4..][..3].copy_from_slice(&c)));
    let blue = [0, 0, 200];
    for y in (45..630).step_by(3) {
        (82..872).for_each(|x| dot(x, y, 1, [255; 3]));
    }
    let y_at = |k: usize| if joined { 500 - 30 * k } else { 150 + (k * 170) % 400 };
    if joined {
        (130..=690).for_each(|x| dot(x, 500 - (x - 130) * 3 / 8, 1, blue));
    } else {
        (100..850).for_each(|x| [100, 600].into_iter().for_each(|y| dot(x, y, 1, blue)));
        (100..600).for_each(|y| [100, 850].into_iter().for_each(|x| dot(x, y, 1, blue)));
    }
    let mut seen = Vec::new();
    for k in 0..8 {
        let (x, y) = (130 + 80 * k, y_at(k));
        dot(x, y, 5, blue);
        let (mut shape, mut fill) = ([0.0; 11], [0.0; 3]);
        (shape[0], fill[0]) = (1.0, 1.0);
        seen.push(SeenMarker { x: x as f64 + 0.5, y: y as f64 + 0.5, width: 11.0, score: 0.9, shape, fill });
    }
    let (mut w, _) = figure("xy-dashed-release", "xy");
    w.image = Some(Arc::new(img));
    w.extraction.inputs.readers = Some(Arc::new(Told { seen, ..Default::default() }));
    w.run_now(RunKind::AutoExtract);
    w
}

#[test]
fn a_frame_in_the_ink_of_the_markers_does_not_make_them_a_line() {
    let w = scatter_in_a_frame(false);
    assert_eq!(with_points(&w).iter().map(|s| s.1).collect::<Vec<_>>(), [8], "{:?}", w.extraction.said.auto);
}

#[test]
fn markers_with_a_line_through_them_are_still_read_along_the_line() {
    let w = scatter_in_a_frame(true);
    let read: usize = with_points(&w).iter().map(|s| s.1).sum();
    assert!(read >= 8, "{:?} {:?}", with_points(&w), w.extraction.said.auto);
    assert!(w.session.all_series().iter().flat_map(|s| s.all_points()).all(|p| (p.y - (500.0 - (p.x - 130.0) * 3.0 / 8.0)).abs() < 4.0));
}

/// A black drawing on white, the letters of a name in it, and what the models say of it.
fn drawn_in_one_ink(shapes: impl Fn(&mut dyn FnMut(usize, usize, usize)), markers: &[(usize, usize)], looks: Option<f64>, read: bool) -> Workspace {
    let mut img = Raster { rgba: vec![255; 900 * 700 * 4], width: 900, height: 700 };
    let mut dot = |x: usize, y: usize, r: usize| (y - r..=y + r).for_each(|y| (x - r..=x + r).for_each(|x| img.rgba[(y * 900 + x) * 4..][..3].copy_from_slice(&[30, 30, 30])));
    shapes(&mut dot);
    // the strokes of a name, each as long as a short piece of a line
    for k in 0..6 {
        (180..212).for_each(|y| dot(150 + 16 * k, y, 1));
        (0..10).for_each(|x| dot(150 + 16 * k + x, if k % 2 == 0 { 180 } else { 211 }, 1));
    }
    let mut seen = Vec::new();
    for &(x, y) in markers {
        dot(x, y, 5);
        let (mut shape, mut fill) = ([0.0; 11], [0.0; 3]);
        (shape[0], fill[0]) = (1.0, 1.0);
        seen.push(SeenMarker { x: x as f64 + 0.5, y: y as f64 + 0.5, width: 11.0, score: 0.9, shape, fill });
    }
    let (mut w, _) = figure("xy-dashed-release", "xy");
    w.image = Some(Arc::new(img));
    let words = if read { vec![("Culmination", [146.0, 174.0, 246.0, 218.0])] } else { vec![] };
    w.extraction.inputs.readers = Some(Arc::new(Told { seen, scatter: looks, words, ..Default::default() }));
    w.run_now(RunKind::AutoExtract);
    w
}

/// 3.8, docs/v3.8-word-cases.md: markers close to each other, and in one ink with them a cross through zero and a ring round
/// some of them. By their markers alone such a figure passes for a line chart; it does not look like one.
#[test]
fn on_a_figure_that_looks_like_a_scatter_plot_rules_and_rings_are_no_data() {
    let markers: Vec<(usize, usize)> = (0..14).map(|k| (520 + 16 * k, 400 + 8 * k)).collect();
    let shapes = |dot: &mut dyn FnMut(usize, usize, usize)| {
        (80..880).for_each(|x| dot(x, 330, 1));
        (42..655).for_each(|y| dot(470, y, 1));
        (0..2000).map(|k| k as f64 * 0.00314159).for_each(|a| dot((625.0 + 160.0 * a.cos()) as usize, (450.0 + 110.0 * a.sin()) as usize, 1));
    };
    let read = |looks| with_points(&drawn_in_one_ink(shapes, &markers, looks, true)).iter().map(|s| s.1).collect::<Vec<_>>();
    assert_eq!(read(Some(0.9)), [14]);
    assert_ne!(read(None), [14], "this figure does not show it");
}

/// 3.8: a name printed in a line chart, in the ink of its line.
#[test]
fn a_name_in_the_plot_is_no_line() {
    let line = |dot: &mut dyn FnMut(usize, usize, usize)| (100..860).for_each(|x| dot(x, 600 - (x - 100) / 2, 1));
    let read = |read| with_points(&drawn_in_one_ink(line, &[], Some(0.01), read));
    let with = read(true);
    assert_eq!(with.len(), 1, "{with:?}");
    assert!(with[0].1 > 100);
    assert!(read(false).len() > 1, "this figure does not show it");
}
