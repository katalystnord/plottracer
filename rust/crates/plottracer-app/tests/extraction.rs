//! The data extraction, legend and error bars tools on the sample figures: calibrated from each figure's truth file,
//! read as a user would press them, and held against that truth and against what today's app says for the same press
//! (`ui/__tests__/workspace.e2e.test.ts` and `websiteShots.e2e.test.ts`). The models are stood in for: these tests are
//! about what the tools do with what they are told.

use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use plottracer_app::app::PlotTracerApp;
use plottracer_app::extraction::{FigureReaders, RunKind};
use plottracer_app::raster::Raster;
use plottracer_app::workspace::Workspace;
use plottracer_core::algorithms::detected_bars::DetectedBarProposal;
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_core::algorithms::find_lines::labels::RawRead;
use plottracer_core::model::export_precision::PrecisionMode;
use plottracer_engine::canvas_click_route::EyedropperTarget;
use plottracer_engine::canvas_view::image_to_screen;
use plottracer_engine::data_area::DataArea;
use plottracer_engine::image_edit::CropRect;
use plottracer_engine::legend_read::OcrWord;
use plottracer_engine::picture_axes::Detection;
use plottracer_engine::tool_mode::ToolMode;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn truth(name: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(repo().join(format!("samples/{name}.truth.json"))).unwrap()).unwrap()
}

/// Walk the calibration with the truth file's own anchors, on a captured figure.
fn calibrate(w: &mut Workspace, name: &str, config: &str) -> Value {
    let t = truth(name);
    let anchors = &t["calibration"]["anchors"];
    let n = |v: &Value| v.as_f64().unwrap();
    for _ in 0..40 {
        let Some(step) = w.session.get_current_step() else { break };
        let a = &anchors[step.key.as_str()];
        assert!(a.is_object(), "{name}: no anchor for the step {}", step.key);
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
    assert!(w.session.is_calibrated(), "{name}: {:?}", w.session.get_calibration_error());
    if ["xy", "contour", "histogram"].contains(&config) {
        let at = |k: &str| (n(&anchors[k]["px"]), n(&anchors[k]["py"]));
        let ((x0, y0), (x1, _), (_, y1)) = (at("x1"), at("x2"), at("y2"));
        w.session.set_data_area(DataArea { x: x0, y: y1, width: x1 - x0, height: y0 - y1 });
    }
    t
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
    asked: std::sync::atomic::AtomicUsize,
}

impl FigureReaders for Told {
    fn elements(&self, _: &Raster) -> Result<Vec<Detection>, String> {
        Ok(self.elements.clone())
    }
    fn bars(&self, _: &Raster) -> Result<Vec<DetectedBarProposal>, String> {
        self.asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(self.bars.iter().map(|b| DetectedBarProposal { x0: b[0], y0: b[1], x1: b[2], y1: b[3], score: 0.9 }).collect())
    }
    fn words(&self, _: &Raster, _: &CropRect, whiten: bool) -> Result<Vec<OcrWord>, String> {
        assert!(whiten, "colored ink is taken away before the legend is read");
        Ok(self.words.iter().map(|(t, b)| OcrWord { text: t.to_string(), bbox: IBox { x0: b[0], y0: b[1], x1: b[2], y1: b[3] } }).collect())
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
    assert_eq!(w.extraction.said.info.as_deref(), Some("\"teal\" is not a colour - type a hex value such as #1f77b4, or use the eyedropper to pick the curve's own ink off the figure."));
    assert!(w.session.get_data_points().is_empty());
    w.run_now(RunKind::FindLines);
    assert_eq!(w.extraction.said.summary.as_deref(), Some("Pick the lines\u{2019} colour first (Pick from image takes it off the figure)."));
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
    assert_eq!(w.session.get_dataset_count(), 2, "the line found before stays");
    w.run_now(RunKind::FindOne([200.0, 600.0]));
    assert_eq!(w.extraction.said.summary.as_deref(), Some("No line runs through where you clicked. Press Find this line again and click on the line itself."));
    // split and joined again
    let n = names_and_counts(&w);
    w.cut_at(at(3, 4).0, at(3, 4).1);
    assert_eq!((w.session.get_dataset_count(), w.error.clone()), (3, None));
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
    assert_eq!(w.session.get_dataset_count(), 1);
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
        assert_eq!(w.session.get_datasets()[i].name, format!("Blend {n}"));
        assert!(worst(&w, t["series"][i]["points"].as_array().unwrap(), 3600.0) < 0.01);
    }
    // the website's own figure: nothing to check on it
    assert!(w.extraction.places.is_empty(), "{:?}", w.extraction.places.iter().map(|p| w.place_text(p)).collect::<Vec<_>>());
    let once = names_and_counts(&w);
    w.run_now(RunKind::AutoExtract);
    assert_eq!(names_and_counts(&w), once, "read again, each goes back into the series of its name");
    w.undo();
    w.undo();
    assert_eq!(names_and_counts(&w), [("Series 1".to_string(), 0)]);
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
        let at = w.session.get_datasets().iter().position(|d| d.name == format!("Formulation {n}")).unwrap();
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
    assert_eq!(w.session.get_dataset_count(), 2);
    near(&read(&w, 1), 1);
    assert_eq!(told.asked.load(std::sync::atomic::Ordering::SeqCst), 1, "the detector is asked once for a picture");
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
    assert_eq!(w.session.get_dataset_count(), 1);
    assert!(w.calib.refusal.is_none());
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
    assert!(w.session.get_dataset_count() >= t["series"].as_array().unwrap().len(), "{said}");
    assert!(told.asked.load(std::sync::atomic::Ordering::SeqCst) > 0);
    let reads = (0..w.session.get_dataset_count()).filter(|&i| w.session.get_label_read(i as i64).is_some()).count();
    assert!(reads > 0);
    assert!(w.extraction.places.iter().any(|p| w.place_text(p).ends_with("Type its level.")));
    // no level yet: the fill asks for two
    w.fill_levels();
    assert!(w.extraction.said.fill_notice.as_deref().unwrap().starts_with("Set at least two levels first"));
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
    let out = repo().join("rust/target/screenshots");
    std::fs::create_dir_all(&out).unwrap();
    h.render().unwrap().save(out.join(format!("{name}.png"))).unwrap();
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
    let mut h = Harness::builder().with_size(egui::vec2(1440.0, 940.0)).build_eframe(|cc| PlotTracerApp::new(cc));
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
    press(&mut h, "Colour trace");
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
fn error_bars_are_found_and_a_cap_is_dragged_out_of_a_point() {
    let mut h = window("errorbar-failure-time-asymmetric", "xy");
    h.state_mut().w.run_now(RunKind::AutoExtract);
    h.run_steps(3);
    press(&mut h, "Error bars (add to a traced series)");
    shot(&mut h, "ex-08-error-bars");
    h.get_by_role_and_label(Role::TextInput, "Name").click();
    h.run_steps(3);
    shot(&mut h, "ex-09-kinds");
    press(&mut h, "SEM");
    assert_eq!(h.state().w.error_bars.base_name, "SEM");
    press(&mut h, "Find error bars");
    shot(&mut h, "ex-10-error-bars-found");
    assert_eq!(h.state().w.error_bars.found.as_ref().unwrap()[0].0, "Series 1: 14 error bar ends found.");
    h.state_mut().w.undo();
    h.run_steps(3);
    let p = h.state().w.session.get_data_points()[3].clone();
    drag(&mut h, (p.px, p.py), (p.px, p.py - 60.0));
    assert_eq!(h.state().w.session.get_error_columns(0).len(), 2, "{:?}", h.state().w.error_bars.notice);
}
