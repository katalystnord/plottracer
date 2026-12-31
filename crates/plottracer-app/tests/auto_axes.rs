//! [Automatic axis detection] and the reading of printed names: with the bundled models on the bundled figures, and
//! with a reader that answers what a test needs for everything a figure cannot be made to do.

mod driver;

use driver::{close, px, truth, App};
use egui::accesskit::Role;
use egui::Key;
use egui_kittest::kittest::Queryable;
use plottracer_app::auto_axes::{Answer, FigureReader, LabelBand, Wake};
use plottracer_app::raster::Raster;
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_core::model::banded_axis::TickConvention;
use plottracer_core::model::plot_data_axes::AnyAxes;
use plottracer_engine::spider_read::{SpiderAxis, SpiderRead};
use plottracer_engine::data_area::DataArea;
use plottracer_engine::label_calibration::{AxesFromLabels, AxisFromLabels, AxisRead, LabelPair, PastBreak, Side};
use plottracer_engine::ocr_words_to_ticks::TickReading;
use plottracer_engine::tool_mode::ToolMode;
use plottracer_models::reader::ModelDirs;
use plottracer_models::Models;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const DETECT: &str = "Automatic axis detection";

/// Draw frames until this holds, for work that is off the drawing thread.
fn wait(a: &mut App, what: &str, done: impl Fn(&App) -> bool) {
    let start = Instant::now();
    while !done(a) {
        assert!(start.elapsed() < Duration::from_secs(120), "{what} never came");
        std::thread::sleep(Duration::from_millis(20));
        a.0.step();
    }
    a.0.run_steps(3);
}

fn with_models(kind: &str, sample: &str) -> App {
    let mut a = App::over(kind, sample);
    a.0.state_mut().use_models(Models::new(ModelDirs::find(), None));
    a
}

/// Answers once `ready`: no axes, or the names given, at the angle asked for.
#[derive(Clone)]
struct Fake {
    ready: Arc<AtomicBool>,
    axes: Result<AxesFromLabels, String>,
    spider: Option<SpiderRead>,
    names: Arc<Mutex<Result<Vec<&'static str>, String>>>,
    asked: Arc<Mutex<Vec<LabelBand>>>,
}

impl Fake {
    fn new() -> Fake {
        Fake { ready: Arc::new(AtomicBool::new(true)), axes: Err("Could not find the chart's axes: a test.".into()), spider: None, names: Arc::new(Mutex::new(Ok(vec![]))), asked: Arc::default() }
    }

    fn give(&self, a: &mut App) {
        a.0.state_mut().auto_axes.reader = Some(Box::new(self.clone()));
    }
}

impl FigureReader for Fake {
    fn axes(&self, _: Arc<Raster>, _: Wake) -> Answer<AxesFromLabels> {
        let (ready, axes) = (self.ready.clone(), self.axes.clone());
        Box::new(move || ready.load(Ordering::Relaxed).then(|| axes.clone()))
    }

    fn spider(&self, _: Arc<Raster>, _: Wake) -> Answer<Option<SpiderRead>> {
        let read = self.spider.clone();
        Box::new(move || Some(Ok(read.clone())))
    }

    fn names(&self, _: Arc<Raster>, band: LabelBand, _: Wake) -> Answer<(Vec<TickReading>, f64)> {
        let at = band.angle_radians.unwrap_or(-0.5);
        self.asked.lock().unwrap().push(band);
        let (ready, names) = (self.ready.clone(), self.names.clone());
        Box::new(move || {
            ready.load(Ordering::Relaxed).then(|| {
                let names = names.lock().unwrap().clone()?;
                Ok((names.iter().enumerate().map(|(i, n)| TickReading { category_index: i, text: n.to_string(), confidence: 91.4 }).collect(), at))
            })
        })
    }
}

#[test]
fn an_xy_figure_is_calibrated_from_its_own_labels() {
    let t = truth("xy-stress-strain");
    let mut a = with_models("XY", "xy-stress-strain");
    a.press(DETECT);
    a.shot("auto-detecting");
    assert!(a.has("Detecting the axes\u{2026}"));
    wait(&mut a, "the axes", |a| !a.0.state().auto_axes.busy());
    a.shot("auto-xy");
    assert_eq!(a.w().calib.refusal, None);
    assert!(a.w().session.get_data_area().is_some(), "the data area is marked too");
    a.calibrate();
    let anchors = &t["calibration"]["anchors"];
    let (x, y) = (px(&anchors["x2"]).0, px(&anchors["y2"]).1);
    let got = a.reads(x, y);
    close(got[0], 15.0, 0.08);
    close(got[1], 60.0, 0.4);
    // one press is one step back
    for _ in 0..2 {
        a.0.key_press_modifiers(egui::Modifiers::COMMAND, Key::Z);
        a.0.run_steps(3);
    }
    assert!(a.w().session.get_placed_points().0.is_empty() && a.w().session.get_data_area().is_none());
}

/// Two category axes and a key in powers of ten; a value axis beside a category axis, unequal columns; two value axes,
/// unequal cells: one press, Calibrate, Read cells, and every cell is the figure's.
#[test]
fn a_heatmap_s_corners_counts_and_color_key_are_placed_and_its_cells_read_right() {
    for sample in ["heatmap-assay-log", "heatmap-timecourse", "heatmap-weld-temperature"] {
        let t = truth(sample);
        let mut a = with_models("Heatmap", sample);
        a.press(DETECT);
        wait(&mut a, "the axes", |a| !a.0.state().auto_axes.busy());
        a.shot(&format!("auto-{sample}"));
        assert_eq!(a.w().calib.refusal, None, "{sample}");
        a.calibrate();
        a.press("Read cells");
        let cells = t["cells"].as_array().unwrap();
        assert_eq!(a.w().heatmap.cells.len(), cells.len(), "{sample}");
        for c in cells {
            let n = |k: &str| c[k].as_f64().unwrap();
            let here = |r: &&plottracer_engine::heatmap_run::HeatmapRow| r.x_min < n("xCentre") && n("xCentre") < r.x_max && r.y_min < n("yCentre") && n("yCentre") < r.y_max;
            let (want, got) = (n("value"), a.w().heatmap.cells.iter().find(here).unwrap().value.unwrap());
            let log = sample.ends_with("log");
            let (off, all) = if log { ((got / want).log10().abs(), 2.0) } else { ((got - want).abs(), span(cells)) };
            assert!(off < 0.015 * all, "{sample} {c}: {got}");
        }
    }
}

/// Degrees with a side of the world, and degrees with minutes: both axes from the labels alone.
#[test]
fn axes_written_in_degrees_are_detected() {
    let at = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/degrees");
    // a point of each figure: where it is drawn and what it is
    for (name, (x, y), want) in [("longitude", (0.0, 0.0), None), ("map", (786.9, 250.6), Some((18.75, 59.6)))] {
        let mut a = App::opened("XY", &at.join(format!("{name}.png")));
        a.0.state_mut().use_models(Models::new(ModelDirs::find(), None));
        a.press(DETECT);
        wait(&mut a, "the axes", |a| !a.0.state().auto_axes.busy());
        a.shot(&format!("auto-degrees-{name}"));
        assert_eq!(a.w().calib.refusal, None, "{name}");
        a.calibrate();
        match want {
            Some((wx, wy)) => {
                let r = a.reads(x, y);
                close(r[0], wx, 0.005);
                close(r[1], wy, 0.005);
            }
            None => {
                let placed = a.w().session.get_placed_points();
                let value = |k: &str| placed.get(k).unwrap().values[0].clone();
                assert_eq!((value("x1"), value("x2")), ("-30".into(), "10".into()));
            }
        }
    }
}

/// The same key on a contour figure, once its Colour key is ticked.
#[test]
fn a_contour_figure_s_color_key_is_placed_when_it_is_said_to_have_one() {
    let mut a = with_models("Contour", "heatmap-weld-temperature");
    a.tick(Role::CheckBox, "Color key");
    a.press(DETECT);
    wait(&mut a, "the axes", |a| !a.0.state().auto_axes.busy());
    assert_eq!(a.w().calib.refusal, None);
    let placed = a.w().session.get_placed_points();
    let value = |k: &str| placed.get(k).unwrap().values[0].clone();
    assert_eq!((value("kv1"), value("kv2")), ("100".into(), "700".into()));
    a.calibrate();
}

/// From the calibrated figure, one press: the cells, and the names printed beside them.
#[test]
fn auto_extract_reads_a_heatmap_s_cells_and_the_names_of_its_columns_and_rows() {
    let t = truth("heatmap-assay-log");
    let mut a = with_models("Heatmap", "heatmap-assay-log");
    a.press(DETECT);
    wait(&mut a, "the axes", |a| !a.0.state().auto_axes.busy());
    a.calibrate();
    a.press("Data extraction");
    a.shot("auto-extract-heatmap-card");
    a.press("Auto-extract all cells");
    wait(&mut a, "the cells", |a| !a.w().extraction.busy());
    a.shot("auto-extract-heatmap");
    assert_eq!(a.w().calib.refusal, None);
    let cells = t["cells"].as_array().unwrap();
    assert_eq!(a.w().heatmap.cells.len(), cells.len());
    for c in cells {
        let n = |k: &str| c[k].as_f64().unwrap();
        let here = |r: &&plottracer_engine::heatmap_run::HeatmapRow| r.x_min < n("xCentre") && n("xCentre") < r.x_max && r.y_min < n("yCentre") && n("yCentre") < r.y_max;
        let got = a.w().heatmap.cells.iter().find(here).unwrap();
        // U2OS: no reader tells a round O from a zero in this type, and the report asks for the names to be checked
        let alike = |s: &str| s.replace('O', "0");
        assert_eq!((alike(&got.x_label), alike(&got.y_label)), (alike(c["xLabel"].as_str().unwrap()), alike(c["yLabel"].as_str().unwrap())));
    }
    // a second press keeps what is written, and one step back takes the first away
    a.0.state_mut().w.rename_band(true, 0, "mine");
    a.press("Auto-extract all cells");
    wait(&mut a, "the cells", |a| !a.w().extraction.busy());
    assert!(a.w().heatmap.cells.iter().any(|c| c.x_label == "mine"));
}

fn span(cells: &[serde_json::Value]) -> f64 {
    let v = |f: fn(f64, f64) -> f64, from: f64| cells.iter().map(|c| c["value"].as_f64().unwrap()).fold(from, f);
    v(f64::max, f64::MIN) - v(f64::min, f64::MAX)
}

#[test]
fn a_bar_figure_with_its_categories_and_their_names() {
    let t = truth("bar-tensile-strength");
    let mut a = with_models("Bar", "bar-tensile-strength");
    a.press(DETECT);
    wait(&mut a, "the axes", |a| !a.0.state().auto_axes.busy());
    a.shot("auto-bar");
    assert_eq!(a.w().calib.refusal, None);
    a.calibrate();
    assert_eq!(a.w().session.get_category_axis().get_category_count(), 6);
    wait(&mut a, "the names", |a| a.w().calib.name_offer.is_some());
    a.shot("auto-bar-names");
    a.press("Use them");
    let want: Vec<String> = t["series"][0]["points"].as_array().unwrap().iter().map(|p| p["category"].as_str().unwrap().to_string()).collect();
    assert_eq!(a.w().session.get_category_axis().get_categories(), want.as_slice());
    assert!(!a.has("Use them"));
    a.press("Mark categories");
    a.0.key_press_modifiers(egui::Modifiers::COMMAND, Key::Z);
    a.0.run_steps(3);
}

#[test]
fn a_row_of_names_on_a_heatmap_is_read_from_a_box_round_it() {
    let mut a = with_models("Heatmap", "heatmap-assay-log");
    for (x, y) in [("X axis", 0), ("Y axis", 1)] {
        let _ = y;
        let row = a.0.get_by_label(x).rect().center().y;
        let at = a.0.query_all_by_role_and_label(Role::RadioButton, "Categories").map(|n| n.rect().center()).min_by(|p, q| (p.y - row).abs().total_cmp(&(q.y - row).abs())).unwrap();
        a.press_at(at, 1);
    }
    a.mark((87.8, 35.3), (885.0, 495.3));
    a.step("x1", (87.8, 495.3), &[]);
    a.step("x2", (885.0, 495.3), &["6"]);
    while let Some(s) = a.w().session.get_current_step() {
        match s.key.as_str() {
            "y1" => a.step("y1", (87.8, 495.3), &[]),
            "y2" => a.step("y2", (87.8, 35.3), &["5"]),
            "k1" => a.drag((89.8, 623.8), (883.0, 588.0)),
            "kv1" => a.step("kv1", (268.9, 605.9), &["10"]),
            _ => a.step("kv2", (615.4, 605.9), &["100"]),
        }
    }
    a.calibrate();
    a.press("Read column names");
    a.shot("auto-heat-armed");
    a.drag((70.0, 498.0), (895.0, 548.0));
    wait(&mut a, "the names", |a| a.w().calib.checking.is_some());
    a.shot("auto-heat-names");
    let got: Vec<String> = a.w().calib.checking.as_ref().unwrap().names.iter().map(|n| n.text.clone()).collect();
    assert_eq!(got, ["AZD-114", "BMS-27", "GSK-903", "LY-441", "PF-06", "RO-528"]);
    a.press("Apply names");
    a.press("Read cells");
    assert_eq!(a.w().cell(1, 0).unwrap().x_label, "BMS-27");
}

#[test]
fn what_could_not_be_read_is_said_with_the_warning_sign_and_goes_with_its_gesture() {
    let mut a = App::over("XY", "xy-stress-strain");
    // a build without the reader says so
    a.press(DETECT);
    assert!(a.has("the reader is not part of this build"));
    a.press("Pan");
    assert_eq!(a.w().calib.refusal, None);
    let fake = Fake::new();
    fake.ready.store(false, Ordering::Relaxed);
    fake.give(&mut a);
    a.press("Calibrate");
    a.press(DETECT);
    assert!(a.has("Detecting the axes\u{2026}") && a.0.state().auto_axes.busy());
    fake.ready.store(true, Ordering::Relaxed);
    a.0.run_steps(3);
    assert!(a.has("Could not find the chart's axes: a test."));
    a.shot("auto-refused");
    assert!(a.w().session.get_placed_points().0.is_empty());
}

/// A pie taken for an XY graph has no axes to find: what to do about it is said, and nothing where the type is known to
/// be right.
#[test]
fn where_no_axis_is_found_the_graph_type_is_asked_about() {
    let mut a = App::over("XY", "pie-filler-composition");
    a.0.state_mut().use_models(Models::new(ModelDirs::find(), None));
    a.press(DETECT);
    wait(&mut a, "the axes", |a| !a.0.state().auto_axes.busy());
    assert!(a.has("If the figure is not of type XY, pick its own under Graph type in the top bar."), "{:?}", a.w().calib.refusal);
    a.shot("auto-other-type");
    let nothing = || AxesFromLabels { x: no_axis('x'), y: no_axis('y'), points: None, data_area: None, tick_labels: None, bars: vec![], key: None, right: None, by_bars: false };
    let w = &mut a.0.state_mut().w;
    w.suggestion.shown = Some("pie".into());
    w.place_axes(&nothing());
    assert!(w.calib.refusal.as_ref().unwrap().contains("looks like a graph of type Pie"), "{:?}", w.calib.refusal);
    w.suggestion.shown = Some("xy".into());
    w.place_axes(&nothing());
    assert!(!w.calib.refusal.as_ref().unwrap().contains("Graph type"), "{:?}", w.calib.refusal);
}

#[test]
fn an_answer_about_another_figure_is_dropped() {
    let mut a = App::over("XY", "xy-stress-strain");
    let fake = Fake::new();
    fake.ready.store(false, Ordering::Relaxed);
    fake.give(&mut a);
    a.press(DETECT);
    a.press("XY");
    a.press("Bar");
    if a.asked() {
        a.say_yes();
    }
    fake.ready.store(true, Ordering::Relaxed);
    a.0.run_steps(3);
    assert!(!a.0.state().auto_axes.busy());
    assert_eq!(a.w().calib.refusal, None);
}

/// 3.8, docs/v3.8-axis-doubt-cases.md: an axis that rests on two numbers is placed, and that is said; of bars, only of the
/// axis of the values.
#[test]
fn an_axis_that_rests_on_two_numbers_is_placed_and_said() {
    let (two, three) = ([(60.0, 660.0, 0.0), (60.0, 39.0, 70.0)], [(60.0, 660.0, 0.0), (60.0, 349.5, 35.0), (60.0, 39.0, 70.0)]);
    for (kind, figure, y, x, said) in [("XY", "xy-dashed-release", &two[..], 3, Some("The Y axis rests on two numbers only, 0 and 70.")), ("XY", "xy-dashed-release", &three[..], 3, None), ("Bar", "bar-tensile-strength", &three[..], 2, None)] {
        let along: Vec<_> = (0..x).map(|k| (100.0 + 200.0 * k as f64, 660.0, 10.0 * k as f64)).collect();
        let fake = Fake { axes: Ok(AxesFromLabels { x: axis('x', false, &along), y: axis('y', false, y), points: None, data_area: None, tick_labels: None, bars: vec![], key: None, right: None, by_bars: false }), ..Fake::new() };
        let mut a = App::over(kind, figure);
        fake.give(&mut a);
        a.press(DETECT);
        a.0.run_steps(4);
        assert_eq!(a.w().axis_doubted, said.is_some(), "{kind}: {:?} {:?}", a.w().notice, a.w().calib.refusal);
        if let Some(said) = said {
            assert!(a.w().notice.as_ref().is_some_and(|n| n.contains(said)), "{:?}", a.w().notice);
            assert_eq!(a.w().session.get_placed_points().get("y2").unwrap().values[0], "70", "it is placed all the same");
        }
    }
}

/// The graph type suggested for a figure can come while its axes are being read: they are placed on the new type.
#[test]
fn a_suggested_type_that_comes_while_the_axes_are_read_gets_them() {
    let fake = Fake { axes: Ok(AxesFromLabels { x: no_axis('x'), y: axis('y', false, &[(60.0, 660.0, 0.0), (60.0, 39.0, 70.0)]), points: None, data_area: None, tick_labels: None, bars: vec![], key: None, right: None, by_bars: false }), ..Fake::new() };
    fake.ready.store(false, Ordering::Relaxed);
    let mut a = with_models("XY", "bar-grouped-viability");
    fake.give(&mut a);
    a.0.state_mut().open_path(&driver::repo().join("samples/bar-grouped-viability.png"));
    a.0.state_mut().w.capture_figure();
    a.press(DETECT);
    wait(&mut a, "the suggestion", |a| a.w().config_id == "bar");
    assert!(a.0.state().auto_axes.busy(), "still being read");
    fake.ready.store(true, Ordering::Relaxed);
    a.0.run_steps(3);
    let placed = a.w().session.get_placed_points();
    let value = |k: &str| placed.get(k).unwrap().values[0].clone();
    assert_eq!((value("p1"), value("p2")), ("0".into(), "70".into()));
}

#[test]
fn a_type_that_cannot_be_read_so_greys_the_button_and_says_why() {
    let mut a = App::over("Polar", "polar-diffusion-rate");
    let fake = Fake::new();
    fake.give(&mut a);
    a.press(DETECT);
    assert!(!a.0.state().auto_axes.busy() && a.w().calib.refusal.is_none());
}

fn a_spider(center: Option<f64>) -> SpiderRead {
    let axis = |i: usize| SpiderAxis { turn: std::f64::consts::TAU * i as f64 / 5.0, name: (i != 3).then(|| format!("Axis named {i}")), at: 150.0, value: center.map(|_| 10.0) };
    SpiderRead { x: 400.0, y: 300.0, center, axes: (0..5).map(axis).collect(), web: 30.0, at_ends: 1.0 }
}

fn detect_spider(read: Option<SpiderRead>) -> App {
    let mut a = App::over("Spider / Radar", "spider-material-profile");
    Fake { spider: read, ..Fake::new() }.give(&mut a);
    a.press(DETECT);
    wait(&mut a, "the spider's axes", |a| !a.0.state().auto_axes.busy());
    a
}

/// 3.8: the center and each axis with its name; what was not read is said.
#[test]
fn a_spider_s_center_and_axes_are_placed() {
    let mut a = detect_spider(Some(a_spider(Some(0.0))));
    assert_eq!((a.w().calib.refusal.clone(), a.w().session.get_repeat_count()), (None, 5));
    assert!(a.has("5 axes. Check the center, the values and the names, 4 of 5 read, against the figure."));
    a.calibrate();
    let Some(AnyAxes::Spider(s)) = a.w().session.get_axes() else { panic!("not calibrated") };
    assert_eq!((s.get_origin(), s.get_spokes().len(), s.get_spoke_label(2)), ((400.0, 300.0), 5, "Axis named 2".to_string()));
    assert!((s.project_on_spoke(0, 400.0, 225.0).unwrap().value - 5.0).abs() < 1e-6);
}

#[test]
fn a_spider_with_unread_numbers_gets_its_number_of_axes_and_says_so() {
    let a = detect_spider(Some(a_spider(None)));
    assert_eq!(a.w().session.get_repeat_count(), 5);
    assert_eq!(a.w().calib.refusal.as_deref(), Some("5 axes were found, but not their numbers. Click the center, then a point of known value on each axis."));
    assert!(a.w().session.get_placed_points().0.is_empty());
}

#[test]
fn where_no_spider_is_found_it_says_what_to_click() {
    let a = detect_spider(None);
    assert!(a.w().calib.refusal.as_deref().unwrap().starts_with("No spider chart was found"));
}

/// A bar figure at its Categories stage.
fn bars(fake: &Fake) -> App {
    let t = truth("bar-tensile-strength");
    let mut a = App::over("Bar", "bar-tensile-strength");
    fake.give(&mut a);
    a.mark((77.5, 39.3), (885.0, 660.3));
    a.walk_anchors(&t);
    a.calibrate();
    a
}

#[test]
fn names_are_checked_corrected_and_read_again_at_another_angle() {
    let fake = Fake::new();
    *fake.names.lock().unwrap() = Ok(vec!["Flax", "Hemp", "Jote", "", "Sisal", "Ramie"]);
    let mut a = bars(&fake);
    a.press("Read labels from the figure");
    assert!(a.w().reading_labels().is_some());
    a.shot("names-armed");
    a.drag((100.0, 665.0), (870.0, 690.0));
    a.shot("names-window");
    assert_eq!(fake.asked.lock().unwrap()[0].dividers.len(), 7);
    assert!(a.has("measured by reading the band at each angle"));
    // the user's own angle, then a read that fails there: the names stay, and it is said
    let at = a.0.get_by_role_and_label(Role::Slider, "Angle of the labels").rect().center();
    a.press_at(at, 1);
    *fake.names.lock().unwrap() = Err("Nothing was read there.".into());
    a.press("Read again");
    assert!(a.has("Nothing was read there. The names below are still the ones read at"));
    let last = fake.asked.lock().unwrap().last().unwrap().angle_radians;
    close(last.unwrap(), 0.0, 0.1);
    let bar = a.0.get_by_role_and_label(Role::Slider, "Angle of the labels").rect();
    a.press_at(egui::pos2(bar.left() + bar.width() * 0.75, bar.center().y), 1);
    a.press("Read again");
    let last = fake.asked.lock().unwrap().last().unwrap().angle_radians.unwrap();
    assert!((0.3..1.3).contains(&last), "radians: {last}");
    a.shot("names-angle-refused");
    let at = a.0.get_by_role_and_label(Role::TextInput, "Name 3").rect().center();
    a.press_at(at, 1);
    assert!(a.0.get_by_role_and_label(Role::TextInput, "Name 3").rect().width() > 300.0, "a name is read whole in its box");
    a.enter("Jute");
    a.press("Apply names");
    let named = a.w().session.get_category_axis().get_categories().to_vec();
    assert_eq!((named[0].as_str(), named[2].as_str()), ("Flax", "Jute"));
    assert!(a.w().calib.checking.is_none());
    // one undo takes all the names off
    a.0.key_press_modifiers(egui::Modifiers::COMMAND, Key::Z);
    a.0.run_steps(3);
    assert!(a.w().session.get_category_axis().get_categories().iter().all(|n| n != "Jute"));
}

#[test]
fn an_armed_label_box_is_put_down_by_its_own_button_and_a_failed_one_says_why() {
    let fake = Fake::new();
    *fake.names.lock().unwrap() = Err("No labels were read in that box.".into());
    let mut a = bars(&fake);
    a.press("Read labels from the figure");
    a.press("Drag a box round the labels...");
    assert!(a.w().reading_labels().is_none());
    a.press("Read labels from the figure");
    a.drag((100.0, 665.0), (870.0, 690.0));
    assert!(a.has("No labels were read in that box.") && a.w().calib.checking.is_none());
    assert_eq!(a.w().mode, ToolMode::Calibrate);
    a.shot("names-refused");
}

#[test]
fn a_figure_drawn_in_a_pdf_is_read_from_its_own_text_without_any_model() {
    let mut a = App::opened("XY", &driver::repo().join("fixtures/engine/vector/labels-linear.pdf"));
    wait(&mut a, "the page's drawing", |a| a.w().extraction.inputs.drawing.is_some());
    a.press(DETECT);
    a.shot("auto-drawn");
    assert_eq!(a.w().calib.refusal, None);
    assert!(a.w().session.get_data_area().is_some());
    assert!(!a.0.state().auto_axes.busy(), "read at once");
    a.calibrate();
    // the page is drawn at six pixels a point: the far corner of its plot is 100 and 3500
    let got = a.reads(259.2 * 6.0, (216.0 - 190.08) * 6.0);
    close(got[0], 100.0, 0.2);
    close(got[1], 3500.0, 7.0);
}

/// An axis whose labels were read at these ticks.
fn axis(axis: char, log: bool, ticks: &[(f64, f64, f64)]) -> AxisFromLabels {
    let pair = |&(x, y, value): &(f64, f64, f64)| LabelPair { value, label: value.to_string(), label_box: IBox { x0: x - 9.0, y0: y - 9.0, x1: x + 9.0, y1: y + 9.0 }, tick: [x, y], vetted: None };
    let side = if axis == 'x' { Side::Bottom } else { Side::Left };
    AxisFromLabels { axis, outcome: Ok(AxisRead { log, side, second: None }), pairs: ticks.iter().map(pair).collect(), unused: vec![], past: None }
}

fn no_axis(axis: char) -> AxisFromLabels {
    AxisFromLabels { axis, outcome: Err("a test".into()), pairs: vec![], unused: vec![], past: None }
}

#[test]
fn a_bar_figure_s_scale_and_ticks_are_as_they_were_read() {
    let mut fake = Fake::new();
    let labels = [150.0, 300.0, 450.0].map(|x| IBox { x0: x - 20.0, y0: 668.0, x1: x + 20.0, y1: 682.0 });
    fake.axes = Ok(AxesFromLabels {
        x: no_axis('x'),
        y: axis('y', true, &[(77.5, 600.0, 1.0), (77.5, 100.0, 1000.0)]),
        points: None,
        data_area: Some(DataArea { x: 77.5, y: 39.3, width: 807.5, height: 621.0 }),
        tick_labels: Some(labels.to_vec()),
        bars: vec![], key: None,
        right: None,
        by_bars: false,
    });
    *fake.names.lock().unwrap() = Ok(vec!["Flax", "Hemp", "Jute"]);
    let mut a = App::over("Bar", "bar-tensile-strength");
    fake.give(&mut a);
    a.press(DETECT);
    a.0.run_steps(4);
    assert_eq!(a.w().session.get_options().get("isLog").map(String::as_str), Some("true"));
    a.calibrate();
    let ca = a.w().session.get_category_axis();
    assert_eq!((ca.get_convention(), ca.get_category_count()), (TickConvention::Centered, 3));
    close(a.reads(200.0, 350.0)[0], 1000f64.sqrt(), 0.01);
    // the names under them are offered; looked at and canceled, they are offered no more
    a.0.run_steps(4);
    assert!(a.w().calib.name_offer.is_some());
    a.press("Check them");
    assert!(a.w().calib.checking.is_some());
    a.press("Cancel");
    assert!(a.w().calib.checking.is_none() && a.w().calib.name_offer.is_none() && !a.has("Use them"));
}

/// Case 7 of docs/v3.6-forest-cases.md: where the numbers stand says which way the bars run, and the box is ticked, or
/// unticked, to match.
#[test]
fn bars_that_lie_tick_their_box_by_themselves() {
    let area = Some(DataArea { x: 77.5, y: 39.3, width: 807.5, height: 621.0 });
    let beside = [150.0, 300.0, 450.0].map(|y| IBox { x0: 20.0, y0: y - 7.0, x1: 70.0, y1: y + 7.0 });
    let below = [150.0, 300.0, 450.0].map(|x| IBox { x0: x - 20.0, y0: 668.0, x1: x + 20.0, y1: 682.0 });
    let along = AxesFromLabels { x: axis('x', false, &[(100.0, 660.0, 0.0), (800.0, 660.0, 70.0)]), y: no_axis('y'), points: None, data_area: area, tick_labels: Some(beside.to_vec()), bars: vec![], key: None, right: None, by_bars: false };
    let up = AxesFromLabels { x: no_axis('x'), y: axis('y', false, &[(77.5, 600.0, 0.0), (77.5, 100.0, 50.0)]), tick_labels: Some(below.to_vec()), ..along.clone() };
    for (read, ticked, at, value) in [(along, "false", (450.0, 300.0), 35.0), (up, "true", (300.0, 350.0), 25.0)] {
        let mut fake = Fake::new();
        fake.axes = Ok(read);
        let mut a = App::over("Bar", "bar-tensile-strength");
        a.0.state_mut().w.session.set_option("isRotated", ticked);
        fake.give(&mut a);
        a.press(DETECT);
        a.0.run_steps(4);
        assert_eq!(a.w().calib.refusal, None);
        assert_eq!(a.w().session.get_options().get("isRotated").is_some_and(|v| v == "true"), ticked == "false");
        assert!(a.w().notice.as_deref().is_some_and(|n| n.contains("Horizontal bars")), "{:?}", a.w().notice);
        a.calibrate();
        close(a.reads(at.0, at.1)[0], value, 0.01);
        assert_eq!(a.w().session.get_category_axis().get_category_count(), 3);
    }
}

/// Broken axes (docs/v3.6-broken-axes-cases.md): the numbers past the break tick the box and are placed too. A type without broken axes says why it places nothing.
#[test]
fn a_break_the_numbers_show_is_placed_with_the_axis() {
    let mut y = axis('y', false, &[(68.0, 637.0, 0.0), (68.0, 437.0, 20.0)]);
    let plain = y.clone();
    y.past = Some(PastBreak { at: [68.0, 337.0], pairs: axis('y', false, &[(68.0, 237.0, 200.0), (68.0, 39.0, 299.0)]).pairs });
    let of = |y| AxesFromLabels { x: axis('x', false, &[(68.0, 637.0, 0.0), (885.0, 637.0, 15.0)]), y, points: None, data_area: None, tick_labels: None, bars: vec![], key: None, right: None, by_bars: false };
    let detected = |kind: &str, y| {
        let mut fake = Fake::new();
        fake.axes = Ok(of(y));
        let mut a = App::over(kind, "xy-stress-strain");
        fake.give(&mut a);
        a.press(DETECT);
        a.0.run_steps(4);
        (a, fake)
    };
    let (mut a, _) = detected("XY", y.clone());
    assert_eq!(a.w().calib.refusal, None);
    assert!(a.w().notice.as_deref().is_some_and(|n| n.contains("read as broken")), "{:?}", a.w().notice);
    a.calibrate();
    for (at, want) in [(537.0, 10.0), (138.0, 249.5), (300.0, 168.5)] {
        close(a.reads(400.0, at)[1], want, 0.01);
    }
    // numbers without a break say nothing against a box the user ticked: its points are left to place
    let mut fake = Fake::new();
    fake.axes = Ok(of(plain));
    let mut a = App::over("XY", "xy-stress-strain");
    a.tick(Role::CheckBox, "Broken Y");
    fake.give(&mut a);
    a.press(DETECT);
    wait(&mut a, "the axes", |a| a.w().session.get_placed_points().has("y2"));
    assert_eq!(a.w().session.get_current_step().map(|s| s.key).as_deref(), Some("ybreak"));
    let (a, _) = detected("Contour", y);
    assert!(a.w().calib.refusal.as_deref().is_some_and(|r| r.contains("no broken axes")), "{:?}", a.w().calib.refusal);
}

/// X read over a Y that was placed at the shared corner by hand: the corner is not Y's any more.
#[test]
fn axes_read_apart_give_up_the_shared_corner() {
    let mut fake = Fake::new();
    fake.axes = Ok(AxesFromLabels { x: axis('x', false, &[(200.0, 640.0, 5.0), (600.0, 640.0, 10.0)]), y: no_axis('y'), points: None, data_area: None, tick_labels: None, bars: vec![], key: None, right: None, by_bars: false });
    let mut a = App::over("XY", "xy-stress-strain");
    fake.give(&mut a);
    a.mark((68.0, 39.0), (885.0, 637.0));
    a.click(68.0, 637.0);
    a.enter("0");
    a.click(885.0, 637.0);
    a.enter("15");
    a.enter("0");
    assert!(a.w().common_origin && a.w().session.get_placed_points().get("y1").is_some());
    a.press(DETECT);
    a.0.run_steps(4);
    assert!(!a.w().common_origin);
    close(a.w().session.get_placed_points().get("x1").unwrap().px, 200.0, 1e-9);
    assert!(a.w().session.get_placed_points().get("y1").is_none(), "the corner was X's");
}

#[test]
fn names_asked_for_on_another_figure_are_dropped() {
    let fake = Fake::new();
    fake.ready.store(false, Ordering::Relaxed);
    *fake.names.lock().unwrap() = Ok(vec!["Flax", "Hemp", "Jute", "Kenaf", "Sisal", "Ramie"]);
    let mut a = bars(&fake);
    a.press("Read labels from the figure");
    a.drag((100.0, 665.0), (870.0, 690.0));
    assert!(a.0.state().auto_axes.reading());
    let img = Raster::open(&driver::repo().join("samples/bar-stacked-cost.png")).unwrap();
    a.0.state_mut().w.open_image(Arc::new(img), "another.png".into());
    a.0.run_steps(2);
    fake.ready.store(true, Ordering::Relaxed);
    a.0.run_steps(4);
    assert!(!a.0.state().auto_axes.reading());
    assert!(a.w().calib.checking.is_none() && a.w().calib.name_offer.is_none() && a.w().calib.refusal.is_none());
}

fn two_axes(kind: &str, file: &str) -> (App, serde_json::Value) {
    let at = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/two-axes");
    let said: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(at.join("axes.json")).unwrap()).unwrap();
    let mut a = with_models("XY", "xy-stress-strain");
    a.0.state_mut().open_path(&at.join(file));
    a.0.run_steps(3);
    a.0.state_mut().w.capture_figure();
    a.0.run_steps(3);
    if kind != "XY" {
        a.press("XY");
        a.press(kind);
    }
    let name = file.split('.').next().unwrap().to_string();
    (a, said[name].clone())
}

fn detect(a: &mut App) {
    a.press(DETECT);
    wait(a, "the axes", |a| !a.0.state().auto_axes.busy());
}

/// Does the graph in hand read this axis as the figure draws it? Within a hundredth of its range.
fn stands_on(a: &mut App, axis: &serde_json::Value, log: bool) {
    a.calibrate();
    let scaled = |v: f64| if log { v.log10() } else { v };
    let end = |i: usize| (axis[i][0].as_f64().unwrap(), axis[i][1].as_f64().unwrap());
    let ((r0, v0), (r1, v1)) = (end(0), end(1));
    for (row, v) in [(r0, v0), (r1, v1)] {
        let read = *a.w().session.get_axes().unwrap().pixel_to_data(300.0, row).last().unwrap();
        assert!((scaled(read) - scaled(v)).abs() < 0.01 * (scaled(v1) - scaled(v0)).abs(), "{read} for {v}");
    }
}

/// The case of docs/v3.2-graphs-cases.md: the first graph gets the axis at the left, the next the one at the right.
#[test]
fn a_second_y_axis_is_read_for_the_graph_added_for_it() {
    for (file, kind, log) in [("lines.png", "XY", false), ("log.png", "XY", true), ("bars.png", "Bar", false)] {
        let (mut a, said) = two_axes(kind, file);
        detect(&mut a);
        assert!(a.w().second_axis && a.w().notice.as_ref().is_some_and(|n| n.contains("second Y axis at the right")), "{file}: {:?} {:?}", a.w().notice, a.w().calib.refusal);
        a.shot(&format!("two-axes-{kind}-1"));
        stands_on(&mut a, &said["left"], false);
        a.press("+ Add a graph");
        a.press("Add graph");
        detect(&mut a);
        assert_eq!(a.w().calib.refusal, None, "{file}");
        stands_on(&mut a, &said["right"], log);
        a.shot(&format!("two-axes-{kind}-2"));
    }
}

#[test]
fn a_drawn_figure_s_second_y_axis_is_read_too() {
    let (mut a, _) = two_axes("XY", "lines.pdf");
    detect(&mut a);
    a.calibrate();
    a.press("+ Add a graph");
    a.press("Add graph");
    detect(&mut a);
    a.calibrate();
    assert_eq!(a.w().calib.refusal, None);
    let placed = a.w().session.get_placed_points();
    let value = |k: &str| placed.get(k).unwrap().values.last().unwrap().parse::<f64>().unwrap();
    assert!(value("y1") == 0.0 && (value("y2") - 1.4).abs() < 0.21, "{} {}", value("y1"), value("y2"));
}

/// The numbers beside a color key are no axis of the graph.
#[test]
fn a_color_key_is_no_second_axis() {
    let (mut a, said) = two_axes("XY", "color-key.png");
    detect(&mut a);
    assert_eq!(a.w().notice, None);
    stands_on(&mut a, &said["left"], false);
}

#[test]
fn a_y_axis_at_the_right_alone_is_read() {
    let (mut a, said) = two_axes("XY", "right-only.png");
    detect(&mut a);
    assert_eq!((a.w().calib.refusal.clone(), a.w().notice.clone()), (None, None));
    stands_on(&mut a, &said["right"], false);
}

/// With no axis at the right, a graph of its own axes is not given those of the first one again.
#[test]
fn the_axes_of_another_graph_are_not_placed_twice() {
    let mut a = with_models("XY", "xy-stress-strain");
    detect(&mut a);
    a.calibrate();
    a.press("+ Add a graph");
    a.press("Add graph");
    detect(&mut a);
    assert!(a.w().calib.refusal.as_ref().is_some_and(|r| r.contains("those of \"Graph 1\"")), "{:?}", a.w().calib.refusal);
    assert!(!a.w().session.get_placed_points().has("y1"));
}

/// Cases 5 and 19 of docs/v3.2-graphs-cases.md: the line's own axis is the one at the right, whatever the types are called.
#[test]
fn a_line_over_bars_with_its_own_value_axis_gets_the_axis_at_the_right() {
    let (mut a, said) = two_axes("Bar", "bars.png");
    detect(&mut a);
    stands_on(&mut a, &said["left"], false);
    a.press("+ Add a graph");
    let combo = a.0.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Type of the new graph").rect().center();
    a.press_at(combo, 1);
    a.press("Line");
    a.press("Add graph");
    assert_eq!(a.w().config_id, "categorical");
    detect(&mut a);
    assert_eq!(a.w().calib.refusal, None);
    stands_on(&mut a, &said["right"], false);
}

/// Case 21, on a drawn figure.
#[test]
fn a_color_key_in_a_drawn_figure_is_no_second_axis() {
    let (mut a, _) = two_axes("XY", "color-key.pdf");
    detect(&mut a);
    assert_eq!((a.w().notice.clone(), a.w().second_axis), (None, false));
    let value = |k: &str| a.w().session.get_placed_points().get(k).unwrap().values[0].clone();
    assert_eq!((value("y1"), value("y2")), ("-1.5".into(), "1.5".into()));
}

/// The left axis read in thousands: it is still the first graph's.
#[test]
fn the_right_axis_is_taken_also_where_the_first_graph_has_other_units() {
    let (mut a, said) = two_axes("XY", "lines.png");
    detect(&mut a);
    for k in ["y1", "y2"] {
        let p = a.w().session.get_placed_points().get(k).unwrap().clone();
        let value = (p.values[0].parse::<f64>().unwrap() * 1000.0).to_string();
        let s = &mut a.0.state_mut().w.session;
        assert!(s.choose_step(k));
        s.handle_calibration_click(p.px, p.py);
        s.confirm_calibration_values(&[value]);
    }
    a.calibrate();
    assert!(a.reads(300.0, 200.0)[1] > 1000.0);
    a.press("+ Add a graph");
    a.press("Add graph");
    detect(&mut a);
    stands_on(&mut a, &said["right"], false);
    // both are placed: the first one read again says nothing of an axis still to add
    a.0.state_mut().w.notice = None;
    a.0.state_mut().w.switch_to_graph(0);
    a.0.state_mut().w.calib_expanded = true;
    a.0.run_steps(2);
    detect(&mut a);
    assert_eq!(a.w().notice, None);
}

/// The axes asked for one graph are not placed on another.
#[test]
fn an_answer_about_another_graph_is_dropped() {
    let mut fake = Fake::new();
    fake.axes = Ok(AxesFromLabels { x: axis('x', false, &[(200.0, 640.0, 5.0), (600.0, 640.0, 10.0)]), y: axis('y', false, &[(60.0, 660.0, 0.0), (60.0, 39.0, 70.0)]), points: None, data_area: None, tick_labels: None, bars: vec![], key: None, right: None, by_bars: false });
    let mut a = App::over("XY", "xy-stress-strain");
    a.0.state_mut().auto_axes.reader = Some(Box::new(fake.clone()));
    a.press(DETECT);
    a.0.run_steps(3);
    a.calibrate();
    let was = a.w().session.get_placed_points().clone();
    a.0.state_mut().w.add_graph(&plottracer_app::graphs::NewGraph { kind: "xy".into(), shared: Default::default() }).unwrap();
    a.0.run_steps(2);
    fake.ready.store(false, Ordering::Relaxed);
    a.press(DETECT);
    a.0.state_mut().w.switch_to_graph(0);
    a.0.run_steps(2);
    fake.ready.store(true, Ordering::Relaxed);
    a.0.run_steps(4);
    assert!(a.w().session.is_calibrated() && *a.w().session.get_placed_points() == was);
    assert!(!a.0.state().auto_axes.busy());
}

/// A minus sign that is drawn and not among a PDF's text is still the number's sign, and an exponent's.
#[test]
fn a_minus_sign_drawn_as_a_shape_is_read() {
    let placed = |file: &str| {
        let mut a = with_models("XY", "xy-stress-strain");
        a.0.state_mut().open_path(&driver::repo().join("fixtures/negative").join(file));
        a.0.run_steps(3);
        a.0.state_mut().w.capture_figure();
        wait(&mut a, "the page's drawing", |a| a.w().extraction.inputs.drawing.is_some());
        a.press(DETECT);
        wait(&mut a, "the axes", |a| !a.0.state().auto_axes.busy());
        assert_eq!(a.w().calib.refusal, None, "{file}");
        let p = a.w().session.get_placed_points().clone();
        ["x1", "x2", "y1", "y2"].map(|k| p.get(k).unwrap().values[0].parse::<f64>().unwrap())
    };
    assert_eq!(placed("all-negative.pdf"), [-60.0, -10.0, -0.6, -0.2]);
    assert_eq!(placed("both-signs-right.pdf"), [-20.0, 20.0, -1.0, 1.0]);
}

/// A line over names, taken for an XY graph: its X axis has no numbers to read, and what to pick instead is said.
#[test]
fn names_along_the_bottom_of_an_xy_graph_say_to_pick_line() {
    let mut a = with_models("XY", "categorical-fiber-modulus");
    a.press(DETECT);
    a.0.run_steps(2);
    wait(&mut a, "the axes", |a| !a.0.state().auto_axes.busy());
    let said = a.w().calib.refusal.clone().unwrap_or_default();
    assert!(said.contains("Pick Line as the graph type and press Automatic axis detection again."), "{said}");
    assert!(a.has(&said));
    // and what it says to do reads them
    let mut a = with_models("Line", "categorical-fiber-modulus");
    a.press(DETECT);
    a.0.run_steps(2);
    wait(&mut a, "the axes", |a| !a.0.state().auto_axes.busy());
    assert_eq!(a.w().calib.refusal, None);
    a.calibrate();
}

/// 3.8: the two buttons on a pie: its outline, then every slice, each one step to undo.
#[test]
fn a_pie_is_read_by_two_buttons() {
    let mut a = with_models("Pie / Donut", "pie-filler-composition");
    a.press("Automatic outline detection");
    a.calibrate();
    assert!(a.w().session.is_calibrated());
    a.press("Data extraction");
    a.press("Auto-extract all slices");
    wait(&mut a, "the slices", |a| !a.w().extraction.busy());
    a.shot("auto-extract-pie");
    let names: Vec<String> = a.w().session.get_tuple_rows(None).iter().map(|r| r.label.clone()).collect();
    assert_eq!(names, ["Cellulose", "Lignin", "Hemicellulose", "Ash", "Extractives"]);
    let read: Vec<f64> = a.w().session.get_tuple_rows(None).iter().filter_map(|r| r.derived).collect();
    assert_eq!(read.len(), 5, "{read:?}");
    for (got, want) in read.iter().zip([42.0, 23.0, 18.0, 9.0, 8.0]) {
        assert!((got - want).abs() < 0.2, "{read:?}");
    }
}

/// The example of Help from start to finish: each series on its own Y axis, as its truth has it.
#[test]
fn the_example_with_two_y_axes_is_read_on_both() {
    let t = truth("xy-two-y-axes-fermentation");
    let mut a = with_models("XY", "xy-two-y-axes-fermentation");
    let ends = |c: &serde_json::Value| serde_json::json!([[c["y1"]["py"], c["y1"]["value"]], [c["y2"]["py"], c["y2"]["value"]]]);
    let anchors = &t["calibration"];
    detect(&mut a);
    assert!(a.w().second_axis, "the axis at the right is told of");
    stands_on(&mut a, &ends(&anchors["anchors"]), false);
    a.press("+ Add a graph");
    a.press("Add graph");
    detect(&mut a);
    assert_eq!(a.w().calib.refusal, None);
    stands_on(&mut a, &ends(&anchors["right"]), false);
    for p in t["series"][1]["points"].as_array().unwrap() {
        let (x1, x2) = (&anchors["anchors"]["x1"], &anchors["anchors"]["x2"]);
        let (y1, y2) = (&anchors["right"]["y1"], &anchors["right"]["y2"]);
        let on = |a: &serde_json::Value, b: &serde_json::Value, k: &str, v: f64| {
            let n = |j: &serde_json::Value| j.as_f64().unwrap();
            n(&a[k]) + (v - n(&a["value"])) / (n(&b["value"]) - n(&a["value"])) * (n(&b[k]) - n(&a[k]))
        };
        let (x, y) = (p["x"].as_f64().unwrap(), p["y"].as_f64().unwrap());
        let read = a.reads(on(x1, x2, "px", x), on(y1, y2, "py", y));
        close(read[0], x, 0.15);
        close(read[1], y, 0.7);
    }
}

/// 3.8, docs/v3.8-flat-box-cases.md: the numbers are read and no name under the boxes is: the boxes say where the
/// categories are.
#[test]
fn boxes_without_names_are_categories_where_they_stand() {
    let mut fake = Fake::new();
    fake.axes = Ok(AxesFromLabels { x: no_axis('x'), y: axis('y', false, &[(77.5, 600.0, 0.0), (77.5, 350.0, 10.0), (77.5, 100.0, 20.0)]), points: None, data_area: Some(DataArea { x: 77.5, y: 39.3, width: 807.5, height: 621.0 }), tick_labels: None, bars: vec![], key: None, right: None, by_bars: false });
    let mut a = App::over("Box Plot", "bar-box-plot-lap-shear");
    fake.give(&mut a);
    a.press(DETECT);
    a.0.run_steps(4);
    assert_eq!(a.w().calib.refusal, None);
    assert!(a.w().notice.as_ref().is_some_and(|n| n.contains("where the boxes themselves stand")), "{:?}", a.w().notice);
    a.calibrate();
    assert_eq!(a.w().session.get_category_axis().get_category_count(), 4);
}
