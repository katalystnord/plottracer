//! What a mistake in the window's wiring got past the walks: these were written because one did, and all but a few (a
//! map saved and calibrated again, where a second guard hides the mistake) were seen failing with it.
mod driver;
mod web;
use driver::*;
use egui::accesskit::Role;
use egui::Key;
use egui_kittest::kittest::Queryable;
use plottracer_engine::tool_mode::ToolMode;
use web::folder;

const SELECT: &str = "Select - Rectangle: Click a point, or drag a box. Click for more modes; Del removes, arrows nudge.";
const ERASE: &str = "Erase - click a point, or drag a box over wrong bits to remove them from every line";
const SHARED: &str = "Common origin - X1 & Y1 are the same point";

fn figure() -> std::path::PathBuf {
    repo().join("samples/xy-stress-strain.png")
}

/// Two points of a calibrated graph, at (5, 5) and (8, 8).
fn two() -> App {
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.tap(250.0, 175.0);
    a.tap(340.0, 130.0);
    assert_eq!(a.points().len(), 2);
    a
}

// ------------------------------------------------------------------ undo

#[test]
fn undo_lets_go_of_a_measurement_half_placed() {
    let mut a = two();
    a.press("Measure");
    a.press("Distance");
    a.tap(500.0, 300.0);
    a.ctrl(Key::Z);
    assert_eq!(a.points().len(), 1);
    a.tap(600.0, 300.0);
    assert!(a.w().measures.list.is_empty(), "the end placed before the undo is gone: this is a first one");
    a.tap(700.0, 300.0);
    assert_eq!(a.w().measures.list.len(), 1);
}

#[test]
fn undo_past_calibrating_puts_the_tool_down() {
    let mut a = two();
    for _ in 0..3 {
        a.ctrl(Key::Z);
    }
    assert!(!a.calibrated());
    assert_eq!(a.mode(), ToolMode::Calibrate, "there is no point to place without axes");
}

#[test]
fn undo_leaves_nothing_picked() {
    let mut a = two();
    a.press(SELECT);
    a.tap(250.0, 175.0);
    a.key(Key::ArrowRight);
    a.ctrl(Key::Z);
    assert_eq!((a.w().active_point, a.w().selected.len()), (None, 0));
    a.key(Key::Delete);
    assert_eq!(a.points().len(), 2);
}

#[test]
fn undo_leaves_nothing_in_hand_in_place_points_either() {
    let mut a = two();
    a.tap(250.0, 175.0);
    a.key(Key::ArrowRight);
    assert_eq!(a.w().active_point, Some(0));
    a.ctrl(Key::Z);
    assert_eq!(a.w().active_point, None);
    a.key(Key::Delete);
    assert_eq!(a.points().len(), 2);
}

#[test]
fn undo_of_a_type_puts_down_a_tool_the_other_type_has_not() {
    let mut a = App::web("Histogram");
    a.calibrate_only();
    a.pick_type("Histogram", "XY");
    a.say_yes();
    assert!(a.calibrated(), "both types read the same axes");
    a.tool("Split a line");
    a.undo();
    assert_eq!(a.w().config_id, "histogram");
    assert_eq!(a.mode(), ToolMode::Extract);
}

#[test]
fn undo_empties_the_box_of_a_step_taken_back() {
    let mut a = App::web("XY");
    a.mark_area((100.0, 100.0), (400.0, 250.0));
    a.tap(100.0, 250.0);
    a.say("0");
    a.tap(400.0, 250.0);
    a.0.event(egui::Event::Text("12".into()));
    a.0.run_steps(2);
    assert_eq!(a.w().value_inputs, ["12"]);
    a.press("Undo (Ctrl+Z)");
    assert!(a.w().value_inputs.iter().all(|v| v.is_empty()), "{:?}", a.w().value_inputs);
}

// ------------------------------------------------------------------ a figure and the next

#[test]
fn another_picture_inherits_nothing() {
    let mut a = two();
    a.press("Measure");
    a.press("Distance");
    a.tap(500.0, 300.0);
    a.tap(600.0, 300.0);
    a.open_by("Open Image", &figure());
    assert!(a.w().measures.list.is_empty() && a.points().is_empty() && !a.calibrated());
    assert_eq!(a.mode(), ToolMode::Calibrate);
    assert!(a.greyed("Undo (Ctrl+Z)"));
}

#[test]
fn another_picture_offers_the_shared_corner_and_asks_for_its_own_area() {
    let mut a = App::web("XY");
    a.mark_area((100.0, 100.0), (400.0, 250.0));
    a.tick(Role::CheckBox, SHARED);
    a.press("Data area");
    a.open_by("Open Image", &figure());
    a.capture();
    assert!(a.w().common_origin);
    assert!(!a.w().calib.data_area_chosen);
}

#[test]
fn a_trace_s_words_go_with_its_figure() {
    let mut a = App::web("XY");
    a.calibrate_only();
    a.trace("#123456", "1");
    let said = a.w().extraction.said.info.clone();
    assert!(said.is_some());
    a.open_by("Open Image", &figure());
    assert_eq!(a.w().extraction.said.info, None);
}

#[test]
fn a_capture_is_where_undo_starts() {
    let a = App::web("Bar");
    assert!(a.greyed("Undo (Ctrl+Z)"), "the type picked before the capture is not a step of it");
}

#[test]
fn a_capture_goes_to_the_calibration() {
    let mut a = App::web_uncaptured("XY", &figure());
    a.press("Pan");
    a.capture();
    assert_eq!(a.mode(), ToolMode::Calibrate);
}

// ------------------------------------------------------------------ another graph type

#[test]
fn a_map_picked_after_the_picture_counts_from_its_bottom() {
    let mut a = App::web("Area");
    a.mark_area((90.0, 150.0), (420.0, 450.0));
    a.tap(100.0, 300.0);
    a.tap(400.0, 300.0);
    a.say("30");
    a.calibrate();
    a.points_tool();
    a.tap(200.0, 150.0);
    let (x, y) = a.points()[0];
    let per_px = 30.0 / (300.0 / a.w().view.scale);
    let height = a.w().image.as_ref().unwrap().height as f64;
    close(a.number(0, 1), x * per_px, 0.1);
    close(a.number(0, 2), (height - 1.0 - y) * per_px, 0.051); // the bottom row of pixels is 0; one decimal is shown
}

#[test]
fn another_type_keeps_the_masks_and_drops_what_was_said_and_picked() {
    let mut a = two();
    a.press("Legend: mark it, detect it, or mask an area");
    a.press("Mask an area");
    a.pull((420.0, 120.0), (480.0, 160.0));
    let masks = a.w().session.get_not_data_regions().len();
    assert_eq!(masks, 1);
    a.press("Error bars (add to a traced series)");
    a.choose("Error for", "Series 1");
    assert!(a.w().error_bars.target.is_some());
    a.press(SELECT);
    a.tap(250.0, 175.0);
    assert_eq!(a.w().selected.len(), 1);
    a.pick_type("XY", "Histogram");
    a.say_yes();
    assert_eq!(a.w().config_id, "histogram");
    assert_eq!(a.w().session.get_not_data_regions().len(), masks);
    assert_eq!(a.w().error_bars.target, None);
    assert_eq!((a.w().active_point, a.w().selected.len()), (None, 0));
    let mut a = App::web("XY");
    a.calibrate_only();
    a.trace("#123456", "1");
    assert!(a.w().extraction.said.info.is_some());
    a.pick_type("XY", "Contour");
    a.say_yes();
    assert_eq!(a.w().extraction.said.info, None);
}

// ------------------------------------------------------------------ what is picked goes with what it was in

#[test]
fn clearing_and_joining_leave_nothing_picked() {
    let mut a = two();
    a.press(SELECT);
    a.pull((230.0, 100.0), (360.0, 200.0));
    a.assert_says("2 points selected");
    a.press("Clear all points in the active series");
    a.say_yes();
    a.assert_silent("points selected");
    assert!(a.w().selected.is_empty());
    let mut a = App::web("Contour");
    a.calibrate_standard();
    for x in [150.0, 200.0, 250.0] {
        a.tap(x, 200.0);
    }
    a.press("+ Add");
    a.points_tool();
    for x in [300.0, 330.0, 360.0] {
        a.tap(x, 150.0);
    }
    a.press(SELECT);
    a.pull((290.0, 130.0), (345.0, 170.0));
    a.assert_says("2 points selected");
    take_row(&mut a, "Join with", "Series 1");
    a.assert_silent("points selected");
    assert!(a.w().selected.is_empty());
}

#[test]
fn a_label_s_reading_taken_as_the_level_is_one_step() {
    let mut a = App::web("Contour");
    a.calibrate_standard();
    a.tap(150.0, 200.0);
    let read = plottracer_engine::contour_label::LabelRead { text: "12.5".into(), value: Some(12.5), refused: None, at: [0.0, 0.0] };
    a.0.state_mut().w.session.set_label_read(0, Some(&read));
    a.0.state_mut().w.commit();
    a.0.run_steps(3);
    one_step(&mut a, "a label's reading taken", |a| a.press("Use"));
}

// ------------------------------------------------------------------ calibrating

#[test]
fn the_shared_corner_s_box_holds_what_it_offers_and_takes_the_keyboard() {
    let mut a = App::web("XY");
    a.mark_area((100.0, 100.0), (400.0, 250.0));
    a.tap(100.0, 250.0);
    a.say("3");
    a.tap(400.0, 250.0);
    a.say("10");
    a.assert_says("3/4 - Y1");
    assert_eq!(a.w().value_inputs, ["0"], "offered");
    assert!(a.0.ctx.egui_wants_keyboard_input(), "the next key is Y1's");
    a.enter("2");
    a.assert_says("4/4 - Y2");
}

#[test]
fn each_value_confirmed_is_one_step_of_undo() {
    let mut a = App::web("XY");
    a.mark_area((100.0, 100.0), (400.0, 250.0));
    a.tap(100.0, 250.0);
    a.say("0");
    a.tap(400.0, 250.0);
    a.say("10");
    let has = |a: &App| ["x1", "x2"].map(|k| a.w().session.get_placed_points().has(k));
    assert_eq!(has(&a), [true, true]);
    a.undo();
    assert_eq!(has(&a), [true, false]);
    a.undo();
    assert_eq!(has(&a), [false, false]);
    assert!(a.area().is_some());
}

#[test]
fn ticking_the_shared_corner_is_one_step_of_undo() {
    let mut a = App::web("XY");
    a.tick(Role::CheckBox, SHARED);
    a.mark_area((100.0, 100.0), (400.0, 250.0));
    a.tap(100.0, 250.0);
    a.say("0");
    a.tap(400.0, 250.0);
    a.say("10");
    a.tick(Role::CheckBox, SHARED);
    assert!(a.w().session.get_pending_pixel().is_some());
    a.undo();
    assert!(a.w().session.get_placed_points().has("x2"), "the tick is what was undone, not the value before it");
}

#[test]
fn a_step_chosen_puts_the_data_area_s_chip_down() {
    let mut a = App::web("XY");
    a.mark_area((100.0, 100.0), (400.0, 250.0));
    a.press("Data area");
    a.press("X2");
    a.tap(400.0, 250.0);
    assert!(a.w().session.get_pending_pixel().is_some(), "the press places X2");
    a.say("10");
    assert!(a.w().session.get_placed_points().has("x2"));
}

#[test]
fn a_press_that_needs_no_value_is_one_step_of_undo() {
    let mut a = App::web("Area");
    a.mark_area((90.0, 150.0), (420.0, 450.0));
    a.tap(100.0, 300.0);
    assert!(a.w().session.get_placed_points().has("p1"));
    a.undo();
    assert!(!a.w().session.get_placed_points().has("p1") && a.area().is_some());
}

#[test]
fn reset_asks_for_a_measurement_too_and_takes_it() {
    let mut a = App::web("XY");
    a.calibrate_only();
    a.press("Measure");
    a.press("Distance");
    a.tap(500.0, 300.0);
    a.tap(600.0, 300.0);
    a.press("Calibrate");
    a.press("Reset calibration");
    assert!(a.asked() && a.calibrated(), "a measurement is work");
    a.say_yes();
    assert!(!a.calibrated() && a.w().measures.list.is_empty());
}

// ------------------------------------------------------------------ every change is one step of undo

/// All of the document that undo brings back.
#[derive(PartialEq, Debug, Clone)]
struct State {
    session: plottracer_engine::calibration_session::SessionSnapshot,
    config: String,
    measures: plottracer_app::measures::Measures,
    provenance: plottracer_engine::project_file::Provenance,
    picture: usize,
}

fn state(a: &App) -> State {
    let w = a.w();
    let picture = w.image.as_ref().map_or(0, |i| std::sync::Arc::as_ptr(i) as usize);
    // which series is looked at is no part of a change
    let mut session = w.session.capture_state();
    session.active_dataset_index = 0;
    // read back, the model has a step's second value beside the step (`placed`) and not here
    let text = session.plot_data.to_string();
    let mut parts = text.split("\"dz\":");
    let first = parts.next().unwrap().to_string();
    let same = parts.fold(first, |t, p| t + "\"dz\":null" + &p[p.find([',', '}']).unwrap()..]);
    session.plot_data = serde_json::from_str(&same).unwrap();
    // no reading of the person's own, written in two ways
    if let Some(l) = session.plot_data.get_mut("heatmapLayer").and_then(|l| l.as_object_mut()) {
        l.retain(|k, v| k != "readings" || v.as_object().is_none_or(|r| !r.is_empty()));
    }
    State { session, config: w.config_id.clone(), measures: w.measures.clone(), provenance: w.provenance.clone(), picture }
}

/// The first lines in which two states part.
fn parted(a: &State, b: &State) -> String {
    let (x, y) = (format!("{a:#?}"), format!("{b:#?}"));
    let at = x.lines().zip(y.lines()).position(|(p, q)| p != q).unwrap_or(0);
    let some = |t: &str| t.lines().skip(at.saturating_sub(6)).take(12).collect::<Vec<_>>().join("\n");
    format!("\n{}\n--- and ---\n{}", some(&x), some(&y))
}

/// Do this, and see that it is one step: one undo brings back all that was before, and one redo all that came of it.
fn one_step(a: &mut App, what: &str, act: impl FnOnce(&mut App)) {
    let before = state(a);
    act(a);
    a.0.run_steps(3);
    let after = state(a);
    assert!(before != after, "{what}: nothing changed");
    assert!(a.w().is_dirty(), "{what}: not known as unsaved");
    a.press("Undo (Ctrl+Z)");
    assert!(state(a) == before, "{what}: undo does not bring back what was before: {}", parted(&before, &state(a)));
    a.press("Redo (Ctrl+Y or Ctrl+Shift+Z)");
    assert!(state(a) == after, "{what}: redo does not bring it again: {}", parted(&after, &state(a)));
}

/// Open a list and take the row of this name nearest it: other lists and headings may show the same name.
fn take_row(a: &mut App, list: &str, row: &str) {
    let from = a.0.query_all_by_role_and_label(Role::ComboBox, list).next().unwrap_or_else(|| panic!("no list {list:?}")).rect().center();
    let shown = |a: &App| a.0.query_all_by_label_contains(row).map(|n| n.rect().center()).collect::<Vec<_>>();
    let before = shown(a);
    a.press_at(from, 1);
    let new: Vec<_> = shown(a).into_iter().filter(|p| !before.contains(p)).collect();
    a.press_at(new[0], 1);
}

#[test]
fn every_change_to_points_and_series_is_one_step() {
    let mut a = two();
    one_step(&mut a, "a point placed", |a| a.tap(300.0, 200.0));
    one_step(&mut a, "a value typed", |a| a.type_cell("Series 1 X", 0, "4"));
    one_step(&mut a, "a point deleted", |a| {
        a.press(SELECT);
        a.tap(300.0, 200.0);
        a.key(Key::Delete);
    });
    one_step(&mut a, "a point erased", |a| {
        a.press(ERASE);
        a.tap(340.0, 130.0);
    });
    a.points_tool();
    a.tap(340.0, 130.0);
    a.tap(300.0, 220.0);
    one_step(&mut a, "a box erased", |a| {
        a.press(ERASE);
        a.pull((290.0, 100.0), (360.0, 230.0));
    });
    a.points_tool();
    a.tap(150.0, 230.0);
    one_step(&mut a, "a point deleted from its menu", |a| {
        a.right_click((150.0, 230.0));
        a.press("Delete point");
    });
    a.tap(250.0, 175.0);
    one_step(&mut a, "Del in Place points", |a| a.key(Key::Delete));
    one_step(&mut a, "a series added", |a| a.press("+ Add"));
    a.points_tool();
    a.tap(150.0, 230.0);
    one_step(&mut a, "a series deleted", |a| {
        a.press("Delete");
        assert!(a.asked(), "a series of one point is asked about");
        a.say_yes();
    });
}

#[test]
fn every_change_to_a_contour_s_lines_is_one_step() {
    let mut a = App::web("Contour");
    a.calibrate_standard();
    for x in [150.0, 200.0, 250.0] {
        a.tap(x, 200.0);
    }
    one_step(&mut a, "a level typed", |a| a.type_in("Level", "0.4"));
    one_step(&mut a, "a level cleared", |a| a.type_in("Level", ""));
    a.press("+ Add");
    a.points_tool();
    for x in [300.0, 330.0, 360.0] {
        a.tap(x, 150.0);
    }
    one_step(&mut a, "points moved to another line", |a| {
        a.press(SELECT);
        a.tap(300.0, 150.0);
        take_row(a, "Move selected points to", "Series 1");
    });
    one_step(&mut a, "two lines joined", |a| take_row(a, "Join with", "Series 1"));
}

#[test]
fn every_change_to_a_bar_chart_is_one_step() {
    let mut a = App::web("Bar");
    a.calibrate_bars(4);
    one_step(&mut a, "a bar drawn", |a| a.pull((130.0, 400.0), (170.0, 250.0)));
    one_step(&mut a, "a category named", |a| a.type_cell("Category", 0, "Flax"));
    one_step(&mut a, "a bar's value typed", |a| a.type_cell("Series 1 Value", 0, "7"));
    one_step(&mut a, "a bar deleted by its cross", |a| a.press("Delete bar 1"));
}

#[test]
fn every_change_to_the_picture_and_the_measurements_is_one_step() {
    let mut a = two();
    a.press("Measure");
    a.press("Set scale");
    one_step(&mut a, "a scale", |a| {
        a.tap(350.0, 200.0);
        a.tap(450.0, 200.0);
        a.say("100");
    });
    a.press("Distance");
    one_step(&mut a, "a distance", |a| {
        a.tap(500.0, 300.0);
        a.tap(600.0, 300.0);
    });
    one_step(&mut a, "a distance deleted", |a| {
        a.right_click((500.0, 300.0));
        a.press("Delete measurement");
    });
    let legend = "Legend: mark it, detect it, or mask an area";
    one_step(&mut a, "a mask", |a| {
        a.press(legend);
        a.press("Mask an area");
        a.pull((420.0, 200.0), (500.0, 300.0));
    });
    one_step(&mut a, "a legend", |a| {
        a.press("Mark legend");
        a.pull((520.0, 200.0), (600.0, 300.0));
    });
    a.press("Edit image (crop, rotate, flip, straighten)");
    one_step(&mut a, "a rotation", |a| a.press("Rotate \u{21bb}"));
    one_step(&mut a, "a flip", |a| a.press("Flip H"));
}

#[test]
fn every_change_to_a_spider_a_pie_and_a_box_is_one_step() {
    let mut a = App::web("Spider / Radar");
    one_step(&mut a, "an axis added", |a| a.press("+ Add axis"));
    one_step(&mut a, "an axis taken away", |a| a.press("\u{2212} Remove axis"));
    a.mark_area((500.0, 300.0), (900.0, 700.0));
    a.tap(700.0, 500.0);
    a.say("0");
    for (i, p) in [(700.0, 350.0), (830.0, 575.0), (570.0, 575.0)].into_iter().enumerate() {
        a.tap(p.0, p.1);
        a.say_all(&["100", ["A", "B", "C"][i]]);
    }
    one_step(&mut a, "calibrating", |a| a.press("Calibrate"));
    a.points_tool();
    one_step(&mut a, "a reading", |a| a.tap(700.0, 425.0));
    one_step(&mut a, "an axis renamed", |a| a.type_cell("Category", 1, "Weight"));

    let mut a = App::web("Pie / Donut");
    a.mark_area((560.0, 360.0), (840.0, 640.0));
    for (x, y) in [(700.0, 380.0), (820.0, 500.0), (700.0, 620.0)] {
        a.tap(x, y);
    }
    a.calibrate();
    a.points_tool();
    a.tap(760.0, 400.0);
    a.tap(840.0, 520.0);
    one_step(&mut a, "a slice named", |a| a.type_cell("Category", 0, "Glass"));
    one_step(&mut a, "a slice closed", |a| a.tap(760.0, 640.0));

    let mut a = App::web("Box Plot");
    a.calibrate_bars(4);
    for y in [385.0, 355.0] {
        one_step(&mut a, "a mark", |a| a.tap(300.0, y));
    }
    a.tap(300.0, 325.0);
    one_step(&mut a, "a mark taken back", |a| a.key(Key::Delete));
}

#[test]
fn every_change_of_the_extraction_s_and_the_analysis_is_one_step() {
    let mut a = two();
    one_step(&mut a, "a fit", |a| {
        a.press("Curve Fit");
        a.press("Fit");
    });
    one_step(&mut a, "a fit cleared", |a| {
        a.press("Curve Fit");
        a.press("Clear");
    });
    one_step(&mut a, "a curve closed", |a| {
        a.press("Geometry");
        a.tick(Role::CheckBox, "Closed curve");
        a.press("Compute");
    });
    a.fold();
    a.press("Error bars (add to a traced series)");
    a.type_in("Name", "SD");
    one_step(&mut a, "an error bar", |a| a.pull((250.0, 175.0), (250.0, 150.0)));
    a.tool("+ Add");
    a.tool("Follow guide points");
    one_step(&mut a, "a guide point", |a| a.tap(420.0, 450.0));
    one_step(&mut a, "another guide point", |a| a.tap(620.0, 130.0));
}

// ------------------------------------------------------------------ a saved project holds all of it

/// What a figure keeps when it is saved, or put aside for another one.
#[derive(PartialEq, Debug)]
struct Kept {
    plot: serde_json::Value,
    config: String,
    measures: plottracer_app::measures::Measures,
    provenance: plottracer_engine::project_file::Provenance,
    size: (usize, usize),
    name: String,
    table: String,
    captured: bool,
    area: String,
}

fn kept(a: &mut App) -> Kept {
    let s = state(a);
    let table = if a.calibrated() { a.text() } else { String::new() };
    let i = a.w().image.as_ref().unwrap();
    Kept { plot: s.session.plot_data, config: s.config, measures: s.measures, provenance: s.provenance, size: (i.width, i.height), name: a.w().image_name.clone(), table, captured: a.w().figure_captured, area: format!("{:?}", a.area()) }
}

fn same(got: &Kept, want: &Kept) {
    let (x, y) = (format!("{got:#?}"), format!("{want:#?}"));
    let at = x.lines().zip(y.lines()).position(|(p, q)| p != q).unwrap_or(0);
    let some = |t: &str| t.lines().skip(at.saturating_sub(12)).take(20).collect::<Vec<_>>().join("\n");
    assert!(got == want, "\n{}\n--- is not ---\n{}", some(&x), some(&y));
}

/// Everything a figure can hold: two series, a typed value, an error bar, a fit, a mask, a legend, a crop, a scale and
/// measurements of each kind.
fn much(a: &mut App) {
    a.calibrate_standard();
    for (x, y) in [(150.0, 225.0), (250.0, 175.0), (340.0, 130.0)] {
        a.tap(x, y);
    }
    a.type_cell("Series 1 X", 0, "2");
    a.press("Curve Fit");
    a.press("Fit");
    a.fold();
    a.press("Geometry");
    a.tick(Role::CheckBox, "Closed curve");
    a.press("Compute");
    a.fold();
    a.press("Error bars (add to a traced series)");
    a.type_in("Name", "SD");
    a.pull((250.0, 175.0), (250.0, 150.0));
    a.tool("+ Add");
    a.type_in("Series name", "Treated");
    a.points_tool();
    a.tap(300.0, 200.0);
    a.press("Measure");
    a.press("Set scale");
    a.tap(350.0, 200.0);
    a.tap(450.0, 200.0);
    a.say("50");
    a.press("Distance");
    a.tap(500.0, 300.0);
    a.tap(600.0, 310.0);
    a.press("Area");
    for (x, y) in [(350.0, 300.0), (400.0, 300.0), (400.0, 400.0)] {
        a.tap(x, y);
    }
    a.press("Finish");
    a.press("Color");
    a.tap(420.0, 330.0);
    a.press("Legend: mark it, detect it, or mask an area");
    a.press("Mask an area");
    a.pull((420.0, 200.0), (500.0, 300.0));
    a.press("Mark legend");
    a.pull((520.0, 200.0), (600.0, 300.0));
    a.press("Edit image (crop, rotate, flip, straighten)");
    a.press("Crop\u{2026}");
    a.pull((90.0, 90.0), (700.0, 450.0));
    a.press("Apply crop");
    assert_eq!((a.w().measures.list.len(), a.w().session.get_not_data_regions().len()), (3, 2));
}

#[test]
fn a_saved_figure_comes_back_with_everything_it_held() {
    let at = folder("wiring-much").join("p.zip");
    let mut a = App::web("XY");
    much(&mut a);
    a.pick_series(0);
    let was = kept(&mut a);
    assert!(was.measures.scale.is_some() && !was.provenance.edits.as_ref().unwrap().is_empty());
    a.save_to(&at);
    let mut b = App::web_empty();
    b.reopen(&at);
    b.pick_series(0);
    same(&kept(&mut b), &was);
    assert!(b.greyed("Undo (Ctrl+Z)"));
    // and in the window it was saved from, over other work
    a.points_tool();
    a.tap(300.0, 160.0);
    a.reopen(&at);
    a.pick_series(0);
    same(&kept(&mut a), &was);
    // saved again as it is, it is the same project
    let again = at.with_file_name("again.zip");
    b.press("Pan");
    b.points_tool();
    b.save_to(&again);
    let (mut p, mut q) = (App::saved(&at), App::saved(&again));
    for v in [&mut p, &mut q] {
        v.as_object_mut().unwrap().retain(|k, _| !k.to_lowercase().contains("saved"));
    }
    assert_eq!(p, q);
}

#[test]
fn a_figure_put_aside_comes_back_as_it_was_and_saves_as_it_was() {
    let at = folder("wiring-aside").join("p.zip");
    let mut a = App::web_uncaptured("XY", &repo().join("samples/multipage-figures.pdf"));
    a.press("Next PDF page");
    a.until("the second page", |a| a.has("Page 2 / 3"));
    a.capture();
    much(&mut a);
    a.pick_series(0);
    let first = kept(&mut a);
    a.press("+ Extract another graph");
    a.settle();
    a.assert_says("Figure 2 of 2");
    a.press("Previous figure");
    same(&kept(&mut a), &first);
    assert!(a.greyed("Undo (Ctrl+Z)"), "undo starts again with each figure");
    a.press("Next figure");
    assert!(!a.w().figure_captured && !a.calibrated() && a.w().measures.list.is_empty());
    a.capture();
    a.calibrate_standard();
    a.tap(250.0, 175.0);
    a.press("Measure");
    a.press("Distance");
    a.tap(500.0, 300.0);
    a.tap(600.0, 310.0);
    let second = kept(&mut a);
    a.save_to(&at);
    let mut b = App::web_empty();
    b.reopen(&at);
    b.assert_says("Figure 2 of 2");
    same(&kept(&mut b), &second);
    b.press("Previous figure");
    b.pick_series(0);
    same(&kept(&mut b), &first);
    // saved while the first is in hand
    b.points_tool();
    b.tap(200.0, 200.0);
    let changed = kept(&mut b);
    b.save_to(&at);
    let mut c = App::web_empty();
    c.reopen(&at);
    c.assert_says("Figure 1 of 2");
    same(&kept(&mut c), &changed);
}

// ------------------------------------------------------------------ the heatmap

/// A heatmap read off its published anchors, up to Calibrate; `rows_named`: its rows are categories.
fn heatmap(rows_named: bool) -> (App, serde_json::Value) {
    let t = truth("heatmap-weld-temperature");
    let mut a = App::over("Heatmap", "heatmap-weld-temperature");
    let k = &t["calibration"]["anchors"];
    a.mark(px(&k["y2"]), px(&k["x2"]));
    if rows_named {
        let y = a.0.get_by_label("Y axis").rect().center().y;
        let at = a.0.query_all_by_role_and_label(Role::RadioButton, "Categories").map(|n| n.rect().center()).min_by(|p, q| (p.y - y).abs().total_cmp(&(q.y - y).abs())).unwrap();
        a.press_at(at, 1);
    }
    while let Some(s) = a.w().session.get_current_step() {
        if s.key == "k1" {
            a.drag(px(&k["k1"]), px(&k["k2"]));
            continue;
        }
        let count = |axis: &str| (t["grid"][axis].as_array().unwrap().len() - 1).to_string();
        let values: Vec<String> = s.value_fields.iter().map(|f| match f.label.as_str() {
            "Columns" => count("x"),
            "Rows" => count("y"),
            _ => k[&s.key]["value"].to_string(),
        }).collect();
        a.step(&s.key, px(&k[&s.key]), &values.iter().map(String::as_str).collect::<Vec<_>>());
    }
    a.calibrate();
    (a, t)
}

/// The cells as the table and the export have them.
fn cells(a: &App) -> String {
    let one = |c: &plottracer_engine::heatmap_run::HeatmapRow| {
        let v = c.value.map(|v| format!("{v:.6}"));
        format!("C{} R{} {:.6}..{:.6} {:.6}..{:.6} {v:?} {:?} {:?} {:?}", c.col, c.row, c.x_min, c.x_max, c.y_min, c.y_max, c.source, c.x_label, c.y_label)
    };
    a.w().heatmap.cells.iter().map(one).collect::<Vec<_>>().join("\n")
}

fn cell_step(a: &mut App, what: &str, act: impl FnOnce(&mut App)) {
    let before = cells(a);
    one_step(a, what, act);
    let after = cells(a);
    a.undo();
    // the cells are read again wherever there is a grid, so they are not taken back to none
    assert!(before.is_empty() || cells(a) == before, "{what}: undo leaves other cells");
    a.press("Redo (Ctrl+Y or Ctrl+Shift+Z)");
    assert_eq!(cells(a), after, "{what}: redo leaves other cells");
}

#[test]
fn every_change_to_a_heatmap_is_one_step_and_the_cells_follow() {
    let (mut a, _) = heatmap(true);
    cell_step(&mut a, "an even grid", |a| a.press("Overlay even grid"));
    cell_step(&mut a, "the grid detected", |a| a.press("Detect grid"));
    cell_step(&mut a, "the cells read", |a| a.press("Read cells"));
    cell_step(&mut a, "a row named", |a| {
        a.double("Row 2 name");
        a.enter("bottom");
    });
    let c = a.w().cell(2, 1).unwrap();
    assert_eq!((c.x_label.as_str(), c.y_label.as_str()), ("", "bottom"));
    let at = a.0.get_by_label_contains("Cell C3 R2:").rect().center();
    a.press_at(at, 1);
    cell_step(&mut a, "a cell's value typed", |a| {
        a.double("Value of C3 R2, picked cell");
        a.enter("400");
    });
    let c = a.w().cell(2, 1).unwrap();
    close(c.value.unwrap(), 400.0, 1.0);
    if a.w().picked_cell().is_none() {
        let at = a.0.get_by_label_contains("Cell C3 R2:").rect().center();
        a.press_at(at, 1);
    }
    cell_step(&mut a, "a cell given back to the key", |a| a.press("Reset to key"));
    a.press("Unfold calibration");
    cell_step(&mut a, "a boundary added", |a| a.press("+ Column boundary"));
    let h = a.w().grid_handles().1.iter().find(|m| m.id == "hmy:1").unwrap().clone();
    cell_step(&mut a, "a boundary dragged", |a| a.drag((h.x, h.y), (h.x, h.y - 12.0)));
}

#[test]
fn a_press_on_the_figure_picks_the_cell_under_it_and_its_value_goes_to_that_cell() {
    let (mut a, t) = heatmap(false);
    a.press("Read cells");
    let c = a.w().cell(2, 1).unwrap();
    let k = &t["calibration"]["anchors"];
    let along = |p: &str, q: &str, v: f64, axis: usize| {
        let at = |s: &str| [px(&k[s]).0, px(&k[s]).1][axis];
        let val = |s: &str| k[s]["value"].as_f64().unwrap();
        at(p) + (v - val(p)) / (val(q) - val(p)) * (at(q) - at(p))
    };
    let at = (along("x1", "x2", (c.x_min + c.x_max) / 2.0, 0), along("y1", "y2", (c.y_min + c.y_max) / 2.0, 1));
    a.press(SELECT);
    a.click(at.0, at.1);
    assert_eq!(a.w().picked_cell(), Some((2, 1)), "in {:?}", a.mode());
    let others = |a: &App| a.w().heatmap.cells.iter().filter(|c| (c.col, c.row) != (2, 1)).map(|c| c.value).collect::<Vec<_>>();
    let was = others(&a);
    a.double("Value of C3 R2, picked cell");
    a.enter("400");
    close(a.w().cell(2, 1).unwrap().value.unwrap(), 400.0, 1.0);
    assert_eq!(others(&a), was);
}

#[test]
fn a_heatmap_s_calibration_reset_leaves_no_cells_and_undo_brings_them_back() {
    let (mut a, _) = heatmap(false);
    a.press("Read cells");
    let was = cells(&a);
    a.press("Unfold calibration");
    a.press("Reset calibration");
    if a.asked() {
        a.say_yes();
    }
    assert!(!a.calibrated() && a.w().heatmap.cells.is_empty());
    a.undo();
    assert_eq!(cells(&a), was);
}

#[test]
fn a_saved_heatmap_and_one_put_aside_keep_grid_names_and_values() {
    let at = folder("wiring-heat").join("p.zip");
    let (mut a, _) = heatmap(true);
    a.press("Read cells");
    a.double("Row 2 name");
    a.enter("bottom");
    let c = a.0.get_by_label_contains("Cell C3 R2:").rect().center();
    a.press_at(c, 1);
    a.double("Value of C3 R2, picked cell");
    a.enter("400");
    a.press("Unfold calibration");
    let h = a.w().grid_handles().1.iter().find(|m| m.id == "hmx:1").unwrap().clone();
    a.drag((h.x, h.y), (h.x + 12.0, h.y));
    let (was, layer) = (cells(&a), a.w().session.capture_state().plot_data["heatmapLayer"].clone());
    a.save_to(&at);
    let mut b = App::web_empty();
    b.reopen(&at);
    assert_eq!(cells(&b), was);
    assert_eq!(b.w().session.capture_state().plot_data["heatmapLayer"], layer);
}

// ------------------------------------------------------------------ the table's cells and what they stand for

/// Two series of bars: the first in categories 1 and 2, the second in 3, 2 and 1, drawn in that order.
fn bars() -> App {
    let mut a = App::web("Bar");
    a.calibrate_bars(4);
    a.pull((130.0, 400.0), (150.0, 250.0));
    a.pull((230.0, 400.0), (250.0, 280.0));
    a.press("+ Add");
    a.points_tool();
    a.pull((355.0, 400.0), (375.0, 310.0));
    a.pull((255.0, 400.0), (275.0, 220.0));
    a.pull((155.0, 400.0), (175.0, 190.0));
    assert_eq!(a.w().session.get_dataset_infos().iter().map(|i| i.point_count).collect::<Vec<_>>(), [4, 6]);
    a
}

/// Where the picked points of the active series stand.
fn picked_at(a: &App) -> Vec<i32> {
    let p = a.points();
    let x0 = a.of(0.0, 0.0).0 as f64;
    let mut x: Vec<i32> = a.w().selected.iter().map(|&i| (p[i].0 * a.w().view.scale + x0).round() as i32).collect();
    x.dedup();
    x
}

#[test]
fn a_bar_picked_in_the_table_is_that_series_bar_and_no_other() {
    let mut a = bars();
    a.pick_series(0);
    a.press(SELECT);
    // the third bar drawn in its series, where the first series has two
    let at = a.cell_at("Series 2 Value", 0);
    a.press_at(at, 1);
    assert_eq!(a.w().session.get_active_dataset_index(), 1);
    assert!(!a.w().selected.is_empty() && picked_at(&a).iter().all(|x| (150..180).contains(x)), "{:?}", picked_at(&a));
    assert_eq!(a.w().active_tuple(), Some(2));
    a.key(Key::Delete);
    assert_eq!(a.sheet().cell(0, 3).text, "-");
    a.assert_number_in(1, 3, 6.0);
    a.assert_number_in(2, 3, 3.0);
    a.assert_number_in(0, 2, 5.0);
}

#[test]
fn a_second_bar_in_a_category_is_deleted_from_its_own_series_while_another_is_in_hand() {
    let mut a = bars();
    a.pull((325.0, 400.0), (340.0, 340.0));
    a.assert_says("not shown above");
    a.pick_series(0);
    let counts = |a: &App| a.w().session.get_dataset_infos().iter().map(|i| i.point_count).collect::<Vec<_>>();
    assert_eq!(counts(&a), [4, 8]);
    a.press("Delete bar 4");
    assert_eq!(counts(&a), [4, 6]);
    a.assert_silent("not shown above");
    a.assert_number_in(2, 3, 3.0);
}

#[test]
fn a_bar_deleted_by_its_cross_leaves_nothing_picked() {
    let mut a = bars();
    a.press(SELECT);
    let at = a.cell_at("Series 2 Value", 1);
    a.press_at(at, 1);
    assert!(!a.w().selected.is_empty());
    a.press("Delete bar 2");
    assert!(a.w().selected.is_empty());
    assert_eq!(a.sheet().cell(1, 3).text, "-");
    a.assert_number_in(1, 2, 4.0);
}

#[test]
fn a_value_wiped_out_in_its_box_is_kept() {
    let mut a = two();
    let was = a.text();
    a.type_cell("Series 1 X", 0, "");
    assert_eq!(a.text(), was);
    a.type_cell("Series 1 X", 0, "  ");
    assert_eq!(a.text(), was);
    a.type_cell("Series 1 X", 0, "five");
    assert_eq!(a.text(), was);
}

#[test]
fn an_empty_slot_pressed_in_another_series_is_filled_in_that_series() {
    let mut a = App::web("Spider / Radar");
    a.mark_area((500.0, 300.0), (900.0, 700.0));
    a.tap(700.0, 500.0);
    a.say("0");
    for (i, p) in [(700.0, 350.0), (830.0, 575.0), (570.0, 575.0)].into_iter().enumerate() {
        a.tap(p.0, p.1);
        a.say_all(&["100", ["A", "B", "C"][i]]);
    }
    a.calibrate();
    a.points_tool();
    a.tap(700.0, 425.0);
    a.tap(765.0, 537.5);
    a.press("+ Add");
    a.points_tool();
    a.tap(700.0, 460.0);
    let at = a.cell_at("Series 1", 2);
    a.press_at(at, 1);
    assert_eq!(a.w().session.get_active_dataset_index(), 0);
    a.points_tool();
    a.tap(635.0, 537.5);
    a.assert_number_in(2, 2, 50.0);
}

#[test]
fn every_change_on_the_calibration_card_is_one_step() {
    let mut a = App::web("XY");
    one_step(&mut a, "the data area", |a| a.mark_area((100.0, 100.0), (400.0, 250.0)));
    one_step(&mut a, "the data area again", |a| {
        a.press("Data area");
        a.pull((110.0, 110.0), (400.0, 250.0));
    });
    assert!(!a.w().calib.data_area_chosen, "marked once, the chip is up again");
    one_step(&mut a, "an option", |a| a.tick(Role::CheckBox, "Log Y"));
    one_step(&mut a, "an option taken back", |a| a.tick(Role::CheckBox, "Log Y"));
    a.tick(Role::CheckBox, SHARED);
    a.tap(100.0, 250.0);
    a.say("7");
    a.tap(400.0, 250.0);
    a.say("10");
    one_step(&mut a, "a placed pixel used again", |a| {
        let at = a.0.query_all_by_role_and_label(Role::Button, "X1").map(|n| n.rect().center()).max_by(|p, q| p.x.total_cmp(&q.x)).unwrap();
        a.press_at(at, 1);
    });
    a.say("0");
    a.tap(100.0, 100.0);
    a.say("10");
    a.calibrate();
    a.points_tool();
    a.tap(250.0, 175.0);
    let was = a.row(0);
    a.press("Unfold calibration");
    one_step(&mut a, "a placed value corrected", |a| {
        a.double("X1 X");
        a.enter("0");
    });
    assert_ne!(a.row(0), was);
}

#[test]
fn every_change_to_the_categories_is_one_step() {
    let mut a = App::web("Bar");
    a.calibrate_bars(4);
    a.press("Unfold calibration");
    one_step(&mut a, "the ticks' meaning", |a| a.tick(Role::RadioButton, "Boundaries"));
    one_step(&mut a, "the ticks' meaning again", |a| a.tick(Role::RadioButton, "Centers"));
    one_step(&mut a, "the categories marked", |a| a.press("Mark categories"));
    a.press("Unfold calibration");
    one_step(&mut a, "the count of the second end", |a| {
        a.double("Cat n Categories");
        a.enter("5");
    });
    a.calibrate();
    assert_eq!(a.w().session.get_category_axis().get_category_count(), 5);
    one_step(&mut a, "a tick dragged", |a| {
        let t = a.w().session.category_tick_markers(None)[1].clone();
        a.drag((t.x, t.y), (t.x + 9.0, t.y));
        let now = &a.w().session.category_tick_markers(None)[1];
        close(now.x, t.x + 9.0, 1.0);
        close(now.y, t.y, 0.01);
    });
}

#[test]
fn a_global_field_typed_is_one_step() {
    let mut a = App::web("Pie / Donut");
    a.mark_area((560.0, 360.0), (840.0, 640.0));
    let total = |a: &App| a.w().session.get_global_field_values().get("total").cloned();
    let was = total(&a);
    one_step(&mut a, "the total", |a| a.type_in("Total", "250"));
    assert_eq!(total(&a).as_deref(), Some("250"));
    a.undo();
    assert_eq!(total(&a), was);
    assert!(a.area().is_some());
}

#[test]
fn a_choice_under_one_turned_off_goes_back_to_its_default() {
    let mut a = App::web("Heatmap");
    let near = |a: &mut App, axis: &str, choice: &str| {
        let y = a.0.get_by_label(axis).rect().center().y;
        let at = a.0.query_all_by_role_and_label(Role::RadioButton, choice).map(|n| n.rect().center()).filter(|p| p.y > y - 8.0).min_by(|p, q| p.y.total_cmp(&q.y)).unwrap();
        a.press_at(at, 1);
    };
    let centred = |a: &App| a.w().session.get_options().get("yTicksCentred").cloned().unwrap_or_default();
    assert_eq!(centred(&a), "false");
    near(&mut a, "Y axis", "Categories");
    near(&mut a, "Y axis", "Centers");
    assert_eq!(centred(&a), "true");
    near(&mut a, "Y axis", "Values");
    assert_eq!(centred(&a), "false", "no grayed control holds a hidden answer");
}

#[test]
fn what_was_typed_for_a_question_that_is_gone_goes_with_it() {
    let mut a = App::web("Polar");
    a.mark_area((500.0, 300.0), (900.0, 700.0));
    let fields = |a: &App| a.w().session.get_current_step().unwrap().value_fields.len();
    a.tick(Role::RadioButton, "Tilted or squashed");
    a.tap(700.0, 500.0);
    a.0.event(egui::Event::Text("5".into()));
    a.0.run_steps(2);
    let was = fields(&a);
    a.tick(Role::RadioButton, "Circular");
    assert_ne!(fields(&a), was);
    assert!(a.w().value_inputs.iter().all(|v| v.is_empty()), "{:?}", a.w().value_inputs);
}

#[test]
fn undo_past_calibrate_opens_the_card() {
    let mut a = App::web("XY");
    a.calibrate_only();
    assert!(!a.w().calib_expanded);
    a.undo();
    assert!(!a.calibrated() && a.w().calib_expanded, "Calibrate is what it now needs");
    a.calibrate();
}

#[test]
fn a_mask_over_a_heatmap_reads_its_cells_again() {
    let (mut a, _) = heatmap(false);
    a.press("Read cells");
    let was = cells(&a);
    let area = a.area().unwrap();
    a.press("Legend: mark it, detect it, or mask an area");
    a.press("Mask an area");
    a.drag((area.x + area.width * 0.55, area.y + area.height * 0.55), (area.x + area.width * 0.95, area.y + area.height * 0.95));
    assert_ne!(cells(&a), was);
    a.undo();
    assert_eq!(cells(&a), was);
}

#[test]
fn names_offered_stand_under_their_ticks_until_they_are_taken() {
    use plottracer_app::calibration::NamesRead;
    use plottracer_engine::ocr_words_to_ticks::TickReading;
    let mut a = App::web("Bar");
    a.calibrate_bars(4);
    a.pull((130.0, 400.0), (170.0, 250.0));
    let names = ["Flax", "Hemp", "Jute", "Sisal"].iter().enumerate().map(|(i, t)| TickReading { category_index: i, text: t.to_string(), confidence: 90.0 }).collect();
    let band = plottracer_engine::image_edit::CropRect { x: 0.0, y: 0.0, width: 10.0, height: 10.0 };
    let read = NamesRead { target: plottracer_app::calibration::LabelTarget::Category, band, names, degrees: 0.0, measured: 0.0, slider: 0.0, notice: None };
    a.0.state_mut().w.calib.name_offer = Some(read);
    a.0.run_steps(3);
    let offered = a.w().canvas.offered_names.clone().expect("in gray under the ticks");
    assert_eq!(offered.iter().map(|n| n.clone().unwrap()).collect::<Vec<_>>(), ["Flax", "Hemp", "Jute", "Sisal"]);
    let read = a.w().calib.name_offer.clone().unwrap();
    one_step(&mut a, "the names taken", |a| a.0.state_mut().w.use_names(&read));
    assert_eq!((0..4).map(|r| a.sheet().cell(r, 1).text.clone()).collect::<Vec<_>>(), ["Flax", "Hemp", "Jute", "Sisal"]);
    a.0.run_steps(3);
    assert!(a.w().canvas.offered_names.is_none());
}

#[test]
fn a_new_picture_is_not_offered_the_last_one_s_names() {
    let mut a = App::web("Bar");
    a.calibrate_bars(4);
    a.0.state_mut().w.calib.refusal = Some("about the last figure".into());
    a.0.state_mut().w.calib.label_row = Some(plottracer_engine::image_edit::CropRect { x: 0.0, y: 0.0, width: 10.0, height: 10.0 });
    a.open_by("Open Image", &figure());
    assert!(a.w().calib.label_row.is_none(), "its row of labels goes with the figure");
}

#[test]
fn levels_are_read_off_the_color_key_at_calibrate_and_a_typed_one_stays() {
    let base = repo().join("fixtures/algorithms/findLines/contour-coloured-key");
    let t: serde_json::Value = serde_json::from_slice(&std::fs::read(base.with_extension("truth.json")).unwrap()).unwrap();
    let k = |k: &str, f: &str| t["calibration"]["anchors"][k][f].as_f64().unwrap();
    let mut a = App::opened("Contour", &base.with_extension("png"));
    a.clear_of_the_card();
    a.mark((k("x1", "px"), k("y2", "py")), (k("x2", "px"), k("x1", "py")));
    a.walk_anchors(&t);
    a.calibrate();
    let line = |level: f64| t["lines"].as_array().unwrap().iter().filter(|l| l["level"].as_f64() == Some(level)).max_by_key(|l| l["points"].as_array().unwrap().len()).unwrap()["points"].as_array().unwrap().clone();
    let at = |p: &serde_json::Value| {
        let along = |a: &str, b: &str, v: f64, f: &str| k(a, f) + (v - k(a, "value")) / (k(b, "value") - k(a, "value")) * (k(b, f) - k(a, f));
        // half a pixel up and left: on the ink itself, which a pixel's number names by its corner
        (along("x1", "x2", p[0].as_f64().unwrap(), "px") - 0.5, along("y1", "y2", p[1].as_f64().unwrap(), "py") - 0.5)
    };
    let some = |l: &[serde_json::Value]| (1..40).map(|i| at(&l[l.len() * i / 42])).collect::<Vec<_>>();
    a.place(&some(&line(24.0)));
    a.press("+ Add");
    a.points_tool();
    for p in some(&line(24.0)) {
        a.click(p.0 + 0.4, p.1);
    }
    a.type_in("Level", "7");
    a.press("Unfold calibration");
    a.tick(Role::CheckBox, "Color key");
    a.step("k1", (761.0, 39.5), &[]);
    a.step("k2", (790.8, 636.7), &[]);
    a.step("kv1", (775.9, 636.72), &["14"]);
    a.step("kv2", (775.9, 93.64), &["34"]);
    a.calibrate();
    let level = |a: &App, i: i64| a.w().session.get_contour_level(i).map(|l| l.value);
    close(level(&a, 0).expect("read off the key"), 24.0, 0.1);
    assert_eq!(level(&a, 1), Some(7.0), "the person's own");
    a.press("Unfold calibration");
    a.tick(Role::CheckBox, "Log level");
    a.calibrate();
    close(level(&a, 0).unwrap(), (14.0f64 * 34.0).sqrt(), 0.1);
    // and off the key again by the card's own button, which is a step
    a.pick_series(0);
    a.type_in("Level", "");
    assert_eq!(level(&a, 0), None);
    a.tool("Find lines");
    one_step(&mut a, "levels read off the key", |a| a.press("Read levels from the color key"));
    close(level(&a, 0).unwrap(), (14.0f64 * 34.0).sqrt(), 0.1);
}

#[test]
fn the_figure_s_own_ticks_found_are_one_step() {
    let t = truth("bar-tensile-strength");
    let mut a = App::over("Bar", "bar-tensile-strength");
    let k = t["calibration"]["anchors"].clone();
    a.mark((px(&k["c1"]).0 - 30.0, px(&k["p2"]).1), (px(&k["c2"]).0 + 30.0, px(&k["p1"]).1));
    while let Some(s) = a.w().session.get_current_step() {
        let p = px(&k[&s.key]);
        // the categories' ends clicked a little beside their ticks
        let at = if s.key.starts_with('c') { (p.0 + 5.0, p.1) } else { p };
        let v = k[&s.key]["value"].to_string();
        a.step(&s.key, at, &if s.value_fields.is_empty() { vec![] } else { vec![v.as_str()] });
    }
    a.calibrate();
    let ticks = |a: &App| a.w().session.category_tick_markers(None).iter().map(|m| m.x).collect::<Vec<_>>();
    let was = ticks(&a);
    one_step(&mut a, "the figure's own ticks", |a| a.press("Find the figure's own ticks"));
    assert!(ticks(&a)[0] < was[0] - 3.0, "{:?} {was:?}", ticks(&a));
}

/// The whole table, headings and all.
fn table(a: &mut App) -> String {
    let s = a.sheet();
    let heads = s.columns.iter().map(|c| c.title.clone()).collect::<Vec<_>>().join("|");
    format!("{heads}\n{}", a.text())
}

#[test]
fn the_table_of_two_series_of_points() {
    let mut a = two();
    a.press("+ Add");
    a.points_tool();
    for x in [130.0, 160.0, 190.0] {
        a.tap(x, 220.0);
    }
    a.pick_series(0);
    assert_eq!(
        table(&mut a),
        "#|Series 1 X|Series 1 Y|Series 2 X|Series 2 Y\n\
         1|5|5|1|2\n\
         2|8|8|2|2\n\
         3|||3|2"
    );
    a.press("Error bars (add to a traced series)");
    a.type_in("Name", "SD");
    a.pull((340.0, 130.0), (340.0, 115.0));
    assert_eq!(
        table(&mut a),
        "#|Series 1 X|Series 1 Y|Series 1 SD upper|Series 1 SD lower|Series 2 X|Series 2 Y\n\
         1|5|5|||1|2\n\
         2|8|8|9|7|2|2\n\
         3|||||3|2"
    );
}

#[test]
fn the_table_of_a_line_over_categories() {
    let mut a = App::web("Line");
    a.calibrate_bars(4);
    for (x, y) in [(450.0, 250.0), (250.0, 200.0), (150.0, 300.0)] {
        a.tap(x, y);
    }
    a.type_cell("Series 1 Category", 0, "Flax");
    a.type_cell("Series 1 Category", 2, "Sisal");
    assert_eq!(
        table(&mut a),
        "#|Series 1 Category|Series 1 Value\n\
         1|Flax|5\n\
         2|-|6.67\n\
         3|Sisal|3.33"
    );
}

#[test]
fn the_table_of_bars_of_a_span_chart_and_their_errors() {
    let mut a = App::web("Span chart");
    a.calibrate_bars(4);
    a.pull((450.0, 300.0), (450.0, 250.0));
    a.pull((350.0, 340.0), (350.0, 220.0));
    a.press("Error bars (add to a traced series)");
    a.type_in("Name", "SD");
    a.pull((350.0, 220.0), (350.0, 205.0));
    assert_eq!(
        table(&mut a),
        "#|Category|Series 1 Min|Series 1 Max|Series 1 Max SD upper|Series 1 Max SD lower\n\
         1|-|-|-||\n\
         2|-|-|-||\n\
         3|-|2|6|6.5|5.5\n\
         4|-|3.33|5||"
    );
}

#[test]
fn the_table_of_two_profiles_of_a_spider() {
    let mut a = App::web("Spider / Radar");
    a.mark_area((500.0, 300.0), (900.0, 700.0));
    a.tap(700.0, 500.0);
    a.say("0");
    for (i, p) in [(700.0, 350.0), (830.0, 575.0), (570.0, 575.0)].into_iter().enumerate() {
        a.tap(p.0, p.1);
        a.say_all(&[["100", "1", "4000"][i], ["A", "B", "C"][i]]);
    }
    a.calibrate();
    a.points_tool();
    a.tap(700.0, 425.0);
    a.tap(755.9, 532.25);
    assert_eq!(a.cells(1)[1], "0.43", "each axis is rounded by its own scale");
    a.type_cell("Series 1", 1, "0.4");
    assert_eq!(
        table(&mut a),
        "#|Category|Series 1\n\
         1|A|50\n\
         2|B|[0.4]\n\
         3|C|-"
    );
}

#[test]
fn the_tables_of_a_pie_a_box_and_a_histogram() {
    let mut a = App::web("Pie / Donut");
    a.mark_area((560.0, 360.0), (840.0, 640.0));
    for (x, y) in [(700.0, 380.0), (820.0, 500.0), (700.0, 620.0)] {
        a.tap(x, y);
    }
    a.calibrate();
    a.points_tool();
    for (x, y) in [(760.0, 400.0), (840.0, 520.0), (760.0, 640.0)] {
        a.tap(x, y);
    }
    a.type_cell("Category", 1, "Glass");
    assert_eq!(
        table(&mut a),
        "#|Category|Value|Delete\n\
         1|-|18.7|\n\
         2|Glass|16.3|\n\
         3|-|-|"
    );
    let mut a = App::web("Histogram");
    a.calibrate_only();
    a.points_tool();
    for (x, y) in [(130.0, 200.0), (160.0, 200.0), (160.0, 150.0), (190.0, 150.0)] {
        a.tap(x, y);
    }
    a.press("Error bars (add to a traced series)");
    a.type_in("Name", "SD");
    a.pull((160.0, 150.0), (160.0, 135.0));
    assert_eq!(
        table(&mut a),
        "#|Bin start|Bin end|Value|SD upper|SD lower|Delete\n\
         1|1|2|3.33|||\n\
         2|2|3|6.67|7.67|5.67|"
    );
    let mut a = App::web("Box Plot");
    a.calibrate_bars(4);
    for (x, ys) in [(450.0, [385.0, 355.0, 325.0, 295.0, 265.0]), (350.0, [380.0, 350.0, 320.0, 290.0, 260.0])] {
        for y in ys {
            a.tap(x, y);
        }
    }
    assert_eq!(
        table(&mut a),
        "#|Category|Series 1 Whisker Lo|Series 1 Q1|Series 1 Median|Series 1 Q3|Series 1 Whisker Hi\n\
         1|-|-|-|-|-|-\n\
         2|-|-|-|-|-|-\n\
         3|-|0.67|1.67|2.67|3.67|4.67\n\
         4|-|0.5|1.5|2.5|3.5|4.5"
    );
}

#[test]
fn a_value_typed_below_a_point_with_error_bars_goes_to_the_point_of_its_row() {
    let mut a = two();
    a.press("Error bars (add to a traced series)");
    a.type_in("Name", "SD");
    a.pull((250.0, 175.0), (250.0, 160.0));
    a.points_tool();
    a.tap(400.0, 220.0);
    assert_eq!(a.cells(2), ["10", "2"]);
    a.type_cell("Series 1 Y", 2, "4");
    assert_eq!(a.cells(2), ["10", "[4]"]);
    assert_eq!(a.cells(0), ["5", "5", "6", "4"]);
    let mut a = App::web("Line");
    a.calibrate_bars(4);
    a.tap(450.0, 250.0);
    a.press("Error bars (add to a traced series)");
    a.type_in("Name", "SD");
    a.pull((450.0, 250.0), (450.0, 235.0));
    a.points_tool();
    a.tap(350.0, 200.0);
    a.type_cell("Series 1 Category", 1, "Hemp");
    assert_eq!(a.cells(1)[0], "Hemp");
    assert_eq!(a.cells(0)[0], "-");
}

#[test]
fn a_press_on_what_another_series_has_not_makes_it_the_one_worked_on() {
    let mut a = bars();
    a.pick_series(1);
    let at = a.cell_at("Series 1 Value", 3);
    a.press_at(at, 1);
    assert_eq!(a.w().session.get_active_dataset_index(), 0);
}

#[test]
fn a_bar_short_of_the_baseline_says_so_where_it_stands_in_another_series() {
    let mut a = App::web("Bar");
    a.calibrate_bars(4);
    a.pull((350.0, 350.0), (350.0, 250.0));
    a.pull((450.0, 400.0), (450.0, 250.0));
    a.press("+ Add");
    let tip = |a: &mut App, row: usize| a.sheet().cell(row, 2).tip.clone().map(|t| t.to_string()).unwrap_or_default();
    assert!(tip(&mut a, 2).contains("does not reach the baseline"), "{}", tip(&mut a, 2));
    assert!(!tip(&mut a, 3).contains("does not reach the baseline"));
    assert!(tip(&mut a, 0).contains("has no"), "{}", tip(&mut a, 0));
}

#[test]
fn a_box_open_in_the_table_closes_when_its_point_is_gone() {
    let mut a = two();
    a.open_cell("Series 1 X", 1);
    assert!(a.0.state().sidebar_state.editing.is_some());
    a.0.state_mut().w.remove_point(1);
    a.0.run_steps(3);
    assert!(a.0.state().sidebar_state.editing.is_none());
    assert_eq!(a.points().len(), 1);
}

// ------------------------------------------------------------------ selecting on the figure

const LASSO: &str = "Lasso - Drag a freeform loop around points";

/// Two lines: (450, 120), (500, 130), (550, 140) and (450, 300), (500, 310), (550, 320); the first in hand.
fn apart() -> App {
    let mut a = App::web("XY");
    a.calibrate_standard();
    for (x, y) in [(450.0, 120.0), (500.0, 130.0), (550.0, 140.0)] {
        a.tap(x, y);
    }
    a.press("+ Add");
    a.points_tool();
    for (x, y) in [(450.0, 300.0), (500.0, 310.0), (550.0, 320.0)] {
        a.tap(x, y);
    }
    a.pick_series(0);
    a
}

fn counts(a: &App) -> Vec<usize> {
    a.w().session.get_dataset_infos().iter().map(|i| i.point_count).collect()
}

fn shift_tap(a: &mut App, x: f32, y: f32) {
    let at = a.on((x, y));
    a.press_with(at, egui::Modifiers::SHIFT);
}

#[test]
fn a_box_and_a_loop_take_the_points_inside_them() {
    let mut a = apart();
    a.press(SELECT);
    a.pull((440.0, 110.0), (520.0, 150.0));
    assert_eq!(a.w().selected, [0, 1]);
    // over both lines: each its own, and the table's are those of the line in hand
    a.pull((480.0, 110.0), (570.0, 330.0));
    a.assert_says("4 points selected");
    assert_eq!(a.w().selected, [1, 2]);
    a.key(Key::Delete);
    assert_eq!(counts(&a), [1, 1]);
    a.undo();
    a.pick_series(0);
    a.press(SELECT);
    a.press(LASSO);
    a.stroke(&[(480.0, 290.0), (570.0, 290.0), (570.0, 335.0), (480.0, 335.0), (480.0, 290.0)]);
    a.assert_says("2 points selected");
    assert!(a.w().selected.is_empty(), "none of them in the line in hand");
    a.key(Key::Delete);
    assert_eq!(counts(&a), [3, 1]);
}

#[test]
fn shift_adds_a_point_to_the_picked_ones_and_takes_it_out_again() {
    let mut a = apart();
    a.press(SELECT);
    a.tap(450.0, 120.0);
    shift_tap(&mut a, 550.0, 140.0);
    assert_eq!(a.w().selected, [0, 2]);
    shift_tap(&mut a, 450.0, 120.0);
    assert_eq!(a.w().selected, [2]);
    shift_tap(&mut a, 500.0, 130.0);
    a.key(Key::Delete);
    assert_eq!(counts(&a), [1, 3]);
    a.assert_row(0, &[11.667, 8.667, 11.667, -3.333]);
}

#[test]
fn whole_series_takes_the_series_under_the_press() {
    let mut a = apart();
    a.press(SELECT);
    a.press(SELECT);
    a.press("Whole series - Click any point \u{2192} select the whole series");
    a.tap(500.0, 130.0);
    assert_eq!(a.w().selected.len(), 3);
    a.pick_series(1);
    a.pick_series(0);
    a.press_at(a.on((450.0, 120.0)), 1);
    shift_tap(&mut a, 550.0, 140.0);
    let mut s = a.w().selected.clone();
    s.sort();
    assert_eq!(s, [0, 1, 2], "each point once");
    // the other line, pressed between two of its points
    a.tap(475.0, 305.0);
    assert_eq!(a.w().session.get_active_dataset_index(), 1);
    a.assert_says("3 points selected");
    a.key(Key::Delete);
    assert_eq!(a.w().session.get_dataset_infos().len(), 1);
    assert_eq!(counts(&a), [3]);
}

#[test]
fn a_press_on_another_line_takes_it_in_hand() {
    let mut a = apart();
    a.press(SELECT);
    a.tap(475.0, 305.0);
    assert_eq!(a.w().session.get_active_dataset_index(), 1);
    assert!(a.w().selected.is_empty());
}

#[test]
fn a_curve_of_guide_points_is_no_line_to_select_beside_others() {
    let mut a = apart();
    a.press("+ Add");
    a.tool("Follow guide points");
    for (x, y) in [(450.0, 200.0), (500.0, 230.0), (550.0, 200.0)] {
        a.tap(x, y);
    }
    let all = counts(&a);
    a.press(SELECT);
    a.pull((440.0, 100.0), (560.0, 330.0));
    assert!(a.w().canvas.lines.is_empty() && a.w().selected.len() == all[2], "the curve's own points only");
    a.pick_series(0);
    a.pull((440.0, 100.0), (560.0, 330.0));
    a.assert_says("6 points selected");
}

#[test]
fn shift_works_on_the_share_of_the_line_in_hand() {
    let mut a = apart();
    a.press(SELECT);
    a.pull((480.0, 110.0), (570.0, 330.0));
    shift_tap(&mut a, 500.0, 130.0);
    a.assert_says("3 points selected");
    a.key(Key::Delete);
    assert_eq!(counts(&a), [2, 1]);
    assert!(a.w().selected.is_empty());
    a.assert_silent("points selected");
}

/// A series that records the error of another, as older projects have it.
fn linked() -> App {
    use plottracer_engine::error_relation::ErrorRelation;
    let mut a = two();
    a.press("+ Add");
    a.points_tool();
    a.tap(250.0, 160.0);
    a.tap(340.0, 145.0);
    let role = plottracer_core::algorithms::error_bar::ErrorRole::Upper;
    assert_eq!(a.0.state_mut().w.session.set_error_relation(1, Some(&ErrorRelation { role, of: "Series 1".into() })), None);
    a.0.state_mut().w.commit();
    a.0.run_steps(3);
    a
}

#[test]
fn a_series_of_errors_shows_how_far_each_stands_from_its_reading() {
    let mut a = linked();
    assert_eq!(table(&mut a), "#|Series 1 X|Series 1 Y|Series 2 \u{394}\n1|5|5|+1\n2|8|8|-1");
}

#[test]
fn a_point_with_an_error_series_takes_its_error_with_it() {
    let mut a = linked();
    a.pick_series(0);
    a.tap(250.0, 175.0);
    a.key(Key::Delete);
    assert_eq!(table(&mut a), "#|Series 1 X|Series 1 Y|Series 2 \u{394}\n1|8|8|-1");
    assert_eq!(counts(&a), [1, 1]);
}

#[test]
fn a_box_loses_all_its_marks_with_one_of_them_and_no_other_box_does() {
    let mut a = App::web("Box Plot");
    a.calibrate_bars(4);
    for x in [450.0, 350.0] {
        for y in [385.0, 355.0, 325.0, 295.0, 265.0] {
            a.tap(x, y);
        }
    }
    a.tap(450.0, 325.0);
    a.key(Key::Delete);
    assert_eq!(a.points().len(), 5);
    assert_eq!(a.cells(2)[1..], ["0.5", "1.5", "2.5", "3.5", "4.5"]);
    assert_eq!(a.cells(3)[1..], ["-"; 5]);
}

#[test]
fn a_guide_point_deleted_puts_the_last_guide_in_hand() {
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.tool("Follow guide points");
    for (x, y) in [(450.0, 200.0), (500.0, 230.0), (550.0, 200.0)] {
        a.tap(x, y);
    }
    a.tap(550.0, 200.0);
    a.key(Key::Delete);
    let roles = a.w().session.get_data_point_roles();
    let at = a.w().active_point.expect("one in hand");
    assert!(roles.len() > 3 && roles[at] == Some(plottracer_engine::canvas_overlays::PointRole::Anchor), "{at} {roles:?}");
    a.right_click((500.0, 230.0));
    a.press("Delete point");
    assert_eq!((a.points().len(), a.w().active_point), (1, Some(0)));
}

#[test]
fn del_goes_back_point_by_point() {
    let mut a = two();
    a.tap(400.0, 200.0);
    a.tap(420.0, 200.0);
    a.key(Key::Delete);
    a.key(Key::Delete);
    a.key(Key::Delete);
    assert_eq!(a.cells(0), ["5", "5"]);
    assert_eq!(a.points().len(), 1);
}

#[test]
fn a_box_erased_over_nothing_is_no_step() {
    let mut a = two();
    a.press(ERASE);
    a.pull((500.0, 300.0), (600.0, 400.0));
    a.undo();
    assert_eq!(a.points().len(), 1, "it is the last point that is undone");
}

#[test]
fn a_point_erased_beside_a_selection_over_two_lines_leaves_it() {
    let mut a = apart();
    a.press(SELECT);
    a.pull((480.0, 110.0), (570.0, 330.0));
    a.press(ERASE);
    a.tap(450.0, 120.0);
    assert_eq!(counts(&a), [2, 3]);
    assert_eq!((a.w().canvas.lines.len(), a.w().selected.len()), (4, 2), "{:?}", a.w().canvas.lines);
    let at: Vec<(i64, i64)> = a.w().canvas.lines.clone();
    assert_eq!(at, [(0, 0), (0, 1), (1, 1), (1, 2)]);
}

#[test]
fn a_bar_dragged_after_half_a_bar_is_a_whole_one() {
    let mut a = App::web("Bar");
    a.calibrate_bars(4);
    a.tap(450.0, 250.0);
    assert_eq!(a.w().session.get_dataset().tuples_snapshot(), [Some(vec![Some(0), None])]);
    a.pull((350.0, 400.0), (350.0, 220.0));
    assert_eq!(table(&mut a), "#|Category|Series 1 Value\n1|-|-\n2|-|-\n3|-|6\n4|-|-");
    assert_eq!(a.w().session.get_dataset().tuples_snapshot()[1], Some(vec![Some(1), Some(2)]));
}

#[test]
fn the_second_mask_s_corner_moves_the_second_mask() {
    let mut a = App::web("XY");
    a.press("Legend: mark it, detect it, or mask an area");
    for x in [450.0, 700.0] {
        a.press("Mask an area");
        a.pull((x, 200.0), (x + 100.0, 300.0));
    }
    let masks = |a: &App| a.w().session.get_not_data_regions().iter().map(|r| [r.x, r.y, r.width, r.height].map(|v| v.round() as i64)).collect::<Vec<_>>();
    let was = masks(&a);
    assert_eq!(was.len(), 2);
    one_step(&mut a, "a mask's corner", |a| a.pull((800.0, 300.0), (850.0, 320.0)));
    let now = masks(&a);
    assert_eq!(now[0], was[0]);
    assert_eq!(now[1], [was[1][0], was[1][1], was[1][2] + 50, was[1][3] + 20]);
}

// ------------------------------------------------------------------ keys and drags

#[test]
fn escape_lets_a_selection_over_two_lines_go() {
    let mut a = apart();
    a.press(SELECT);
    a.pull((480.0, 110.0), (570.0, 330.0));
    a.assert_says("4 points selected");
    a.key(Key::Escape);
    a.assert_silent("points selected");
    a.key(Key::Delete);
    assert_eq!(counts(&a), [3, 3]);
}

#[test]
fn arrows_move_what_is_in_hand_their_own_way_and_each_press_is_one_step() {
    let mut a = App::web("XY");
    a.calibrate_only();
    a.press("Calibrate");
    let at = |a: &App| a.w().session.get_placed_points().get("x2").map(|p| (p.px, p.py)).unwrap();
    a.tap(400.0, 250.0);
    assert_eq!(a.w().active_handle.as_deref(), Some("x2"));
    let was = at(&a);
    one_step(&mut a, "a handle moved down", |a| a.key(Key::ArrowDown));
    let now = at(&a);
    assert!(now.1 > was.1 && now.0 == was.0, "{was:?} {now:?}");
    let mut a = two();
    for (k, x, y) in [(Key::ArrowDown, 0.0, 1.0), (Key::ArrowUp, 0.0, -1.0), (Key::ArrowLeft, -1.0, 0.0), (Key::ArrowRight, 1.0, 0.0)] {
        a.tap(250.0, 175.0);
        let was = a.points()[0];
        one_step(&mut a, "a point moved", |a| a.key(k));
        let now = a.points()[0];
        assert_eq!(((now.0 - was.0).signum() * f64::from(now.0 != was.0), (now.1 - was.1).signum() * f64::from(now.1 != was.1)), (x, y));
        a.undo();
    }
    a.press("Measure");
    a.press("Distance");
    a.tap(500.0, 300.0);
    a.tap(600.0, 300.0);
    a.tap(600.0, 300.0);
    let ends = |a: &App| a.w().measures.list[0].points.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>();
    let was = ends(&a);
    one_step(&mut a, "a measurement's end moved", |a| a.key(Key::ArrowDown));
    let now = ends(&a);
    assert_eq!(now[0], was[0]);
    assert!(now[1].1 > was[1].1 && now[1].0 == was[1].0, "{was:?} {now:?}");
}

#[test]
fn what_is_dragged_lands_under_the_pointer_at_any_zoom() {
    let mut a = two();
    a.wheel_at((300.0, 200.0), -4.0);
    assert!((a.w().view.scale - 1.0).abs() > 0.05);
    let p = a.points()[0];
    a.press(SELECT);
    let from = a.of(p.0, p.1);
    let to = (from.0 + 60.0, from.1 + 45.0);
    let want = (p.0 + 60.0 / a.w().view.scale, p.1 + 45.0 / a.w().view.scale);
    one_step(&mut a, "a point dragged", |a| a.pull(from, to));
    let got = a.points()[0];
    close(got.0, want.0, 0.01);
    close(got.1, want.1, 0.01);
}

// ------------------------------------------------------------------ error bars found

const BARS: &str = "Error bars (add to a traced series)";

#[test]
fn error_bars_found_are_one_step_and_go_to_the_series_chosen() {
    let mut a = App::over("XY", "errorbar-failure-time-asymmetric");
    let t = truth("errorbar-failure-time-asymmetric");
    let k = &t["calibration"]["anchors"];
    a.mark((px(&k["y2"]).0.min(px(&k["x1"]).0), px(&k["y2"]).1), (px(&k["x2"]).0, px(&k["x1"]).1));
    a.walk_anchors(&t);
    a.calibrate();
    a.0.state_mut().w.run_now(plottracer_app::extraction::RunKind::AutoExtract);
    a.0.run_steps(3);
    a.press(BARS);
    a.type_in("Name", "SD");
    one_step(&mut a, "error bars found", |a| a.press("Find error bars and bands"));
    let mut a = apart();
    a.press(BARS);
    a.type_in("Name", "SD");
    a.choose("Error for", "Series 2");
    a.pull((500.0, 310.0), (500.0, 295.0));
    let slots = |a: &App, i: usize| a.w().session.get_error_columns(i as i64).len();
    assert_eq!((slots(&a, 0), slots(&a, 1)), (0, 2), "{:?}", a.w().error_bars.notice);
}

// ------------------------------------------------------------------ exports

fn out(a: &mut App, dir: &std::path::Path, format: &str) -> String {
    let at = dir.join("out.txt");
    a.export(format, &at);
    std::fs::read_to_string(&at).unwrap()
}

#[test]
fn measurements_are_exported_in_their_own_units() {
    let d = folder("wiring-measures");
    let mut a = App::web("XY");
    much(&mut a);
    let csv = out(&mut a, &d, "CSV (.csv)");
    assert_eq!(csv[csv.find("Measurements").unwrap()..].trim_end(), "Measurements\ntool,value,unit,colour\ncolour,,,#ffffff\narea,625,mm\u{b2},\ndistance,50.24937810560445,mm,");
}

#[test]
fn full_precision_writes_more_figures_and_starts_as_the_settings_say() {
    let d = folder("wiring-precision");
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.tap(233.0, 171.0);
    let last = |t: String| t.lines().nth(1).unwrap().split(',').next_back().unwrap().len();
    let auto = last(out(&mut a, &d, "CSV (.csv)"));
    a.press("Export");
    a.tick(Role::CheckBox, "Full precision");
    a.key(Key::Escape);
    let full = last(out(&mut a, &d, "CSV (.csv)"));
    assert!(full > auto, "{full} {auto}");
    // a setting changed is the later word: turned on and off again, the export rounds
    for _ in 0..2 {
        a.press("Settings");
        a.tick(Role::CheckBox, "Full precision");
        a.key(Key::Escape);
    }
    assert_eq!(last(out(&mut a, &d, "CSV (.csv)")), auto);
    let mut b = App::web("XY");
    b.0.state_mut().settings.now.export_full_precision = true;
    b.calibrate_standard();
    b.tap(233.0, 171.0);
    assert_eq!(last(out(&mut b, &d, "CSV (.csv)")), full);
}

#[test]
fn a_heatmap_is_exported_as_its_table_has_it() {
    let d = folder("wiring-heatmap");
    let (mut a, _) = heatmap(true);
    a.press("Detect grid");
    a.press("Read cells");
    a.double("Row 2 name");
    a.enter("bottom");
    let at = a.0.get_by_label_contains("Cell C3 R2:").rect().center();
    a.press_at(at, 1);
    a.double("Value of C3 R2, picked cell");
    a.enter("400");
    let csv = out(&mut a, &d, "CSV (.csv)");
    let lines: Vec<&str> = csv.lines().filter(|l| l.starts_with("column,") || l.starts_with("C1,") || l.starts_with("C3,R2,")).collect();
    let want = [
        "column,row,y label,x min,x max,y min (category index),y max (category index),x centre,y centre (category index),x width,y height (category index),value,value source,uniformity",
        "C1,R1,,0,1.999,0,0.672,0.999,0.336,1.999,0.672,162.4,colour,1",
        "C1,R2,bottom,0,1.999,0.672,2.33,0.999,1.501,1.999,1.657,190.3,colour,1",
        "C3,R2,bottom,4.993,5.996,0.672,2.33,5.495,1.501,1.004,1.657,400,user,1",
    ];
    for w in want {
        assert!(lines.contains(&w), "{w}\n is not in\n{}", lines.join("\n"));
    }
}

// ------------------------------------------------------------------ files

#[test]
fn a_change_made_while_the_project_is_being_written_is_still_unsaved() {
    let at = folder("wiring-while").join("p.zip");
    let mut a = two();
    a.0.state_mut().dialogs.answer_with(Some(at.clone()));
    a.0.get_by_role_and_label(Role::Button, "Save Project").click();
    for _ in 0..6 {
        a.0.step();
        if a.0.state().errand.is_out() {
            break;
        }
    }
    assert!(a.0.state().errand.is_out(), "on its way");
    a.0.state_mut().w.remove_point(0);
    a.settle();
    assert!(at.exists());
    assert!(a.w().is_dirty(), "what was changed since is not in the file");
    a.save_to(&at);
}

#[test]
fn the_next_figure_starts_with_nothing_of_the_last_ones_cards() {
    let at = folder("wiring-next").join("p.zip");
    let mut a = two();
    a.save_to(&at);
    let mut a = two();
    a.press(BARS);
    a.pull((250.0, 175.0), (250.0, 150.0));
    assert!(a.w().error_bars.notice.is_some());
    a.type_in("Name", "SD");
    a.0.state_mut().w.error_bars.notice = Some("said".into());
    a.0.state_mut().w.extraction.said.summary = Some("9 lines found".into());
    a.0.state_mut().w.common_origin = false;
    a.0.state_mut().w.marks_hidden = true;
    a.reopen(&at);
    assert_eq!(a.w().error_bars.notice, None);
    assert_eq!(a.w().error_bars.base_name, "SD", "the name typed stays");
    assert!(a.w().off_axis.is_none() && !a.w().marks_hidden && a.w().common_origin && a.w().extraction.said.summary.is_none());
    assert!(!a.w().is_dirty());
}

#[test]
fn a_project_of_one_figure_opened_over_several_is_alone_and_clean() {
    let d = folder("wiring-over");
    let mut a = two();
    a.save_to(&d.join("one.zip"));
    let mut a = App::web_uncaptured("XY", &repo().join("samples/multipage-figures.pdf"));
    for _ in 0..2 {
        a.capture();
        a.calibrate_standard();
        if !a.w().documents.figures.several() {
            a.press("+ Extract another graph");
            a.settle();
        }
    }
    a.save_to(&d.join("two.zip"));
    let source = |p: &std::path::Path| {
        let files = plottracer_engine::zip_read::unzip_bounded(&std::fs::read(p).unwrap(), 1e9).unwrap();
        files.iter().map(|f| (f.0.clone(), f.1.len())).filter(|f| f.0.contains("pdf")).collect::<Vec<_>>()
    };
    let had = source(&d.join("two.zip"));
    assert_eq!(had.len(), 1, "the document goes with the project");
    let mut b = App::web_empty();
    b.reopen(&d.join("two.zip"));
    b.save_to(&d.join("again.zip"));
    assert_eq!(source(&d.join("again.zip")), had);
    b.press("Export");
    b.assert_silent("Calibrate the axes before");
    b.key(Key::Escape);
    b.reopen(&d.join("one.zip"));
    assert!(!b.w().is_dirty());
    b.assert_silent("Figure 2 of 2");
    assert!(!b.w().documents.figures.several());
    b.save_to(&d.join("one-again.zip"));
    assert_eq!(b.points().len(), 2);
    assert!(source(&d.join("one-again.zip")).is_empty());
}

#[test]
fn a_picture_opened_is_saved_as_it_was_opened() {
    let d = folder("wiring-picture");
    let png = repo().join("samples/xy-stress-strain.png");
    let mut a = App::web_empty();
    a.open_by("Open Image", &png);
    a.capture();
    a.calibrate_standard();
    a.save_to(&d.join("p.zip"));
    let files = plottracer_engine::zip_read::unzip_bounded(&std::fs::read(d.join("p.zip")).unwrap(), 1e9).unwrap();
    let was = std::fs::read(&png).unwrap();
    assert!(files.iter().any(|f| f.1 == was), "{:?} {}", files.iter().map(|f| (&f.0, f.1.len())).collect::<Vec<_>>(), was.len());
    // and once more after it was opened from the project
    let mut b = App::web_empty();
    b.reopen(&d.join("p.zip"));
    b.save_to(&d.join("q.zip"));
    let files = plottracer_engine::zip_read::unzip_bounded(&std::fs::read(d.join("q.zip")).unwrap(), 1e9).unwrap();
    assert!(files.iter().any(|f| f.1 == was));
}

// ------------------------------------------------------------------ measurements

/// Each measurement: its tool, its points and the place of its label.
fn placed(a: &App) -> Vec<(String, Vec<(f64, f64)>, (f64, f64))> {
    a.w().measures.list.iter().map(|m| (m.tool.as_str().to_string(), m.points.iter().map(|p| (p.x, p.y)).collect(), (m.label_at.x, m.label_at.y))).collect()
}

#[test]
fn measurements_go_with_the_picture_when_it_is_cropped_or_turned() {
    let mut a = App::web("XY");
    much(&mut a);
    let was = placed(&a);
    let height = a.w().image.as_ref().unwrap().height as f64;
    a.press("Rotate \u{21bb}");
    let turn = |(x, y): (f64, f64)| (height - y, x);
    for (now, was) in placed(&a).iter().zip(&was) {
        assert_eq!(now.0, was.0);
        for (p, q) in now.1.iter().chain([&now.2]).zip(was.1.iter().chain([&was.2])) {
            let q = turn(*q);
            assert!((p.0 - q.0).abs() <= 1.0 && (p.1 - q.1).abs() <= 1.0, "{}: {p:?} {q:?}", now.0);
        }
    }
}

#[test]
fn measurements_after_an_opened_project_keep_apart_and_the_newest_is_first() {
    let at = folder("wiring-ids").join("p.zip");
    let mut a = two();
    a.press("Measure");
    a.press("Distance");
    for x in [500.0, 520.0] {
        a.tap(x, 300.0);
        a.tap(x, 340.0);
    }
    let xs = |a: &App| placed(a).iter().map(|m| m.1[0].0.round() as i64).collect::<Vec<_>>();
    let newest = xs(&a);
    assert!(newest[0] > newest[1], "{newest:?}");
    let text = placed(&a);
    a.save_to(&at);
    let doc = App::saved(&at);
    let listed = doc.to_string();
    assert!(listed.contains("\"labelAt\"") && listed.contains("\"label\""), "{listed}");
    let mut b = App::web_empty();
    b.reopen(&at);
    assert_eq!(placed(&b), text);
    b.press("Measure");
    b.press("Distance");
    b.tap(560.0, 300.0);
    b.tap(560.0, 340.0);
    let ids: std::collections::HashSet<_> = b.w().measures.list.iter().map(|m| m.id.clone()).collect();
    assert_eq!(ids.len(), 3);
    // the first end is taken and moved, and the label goes along
    b.tap(560.0, 300.0);
    b.key(Key::ArrowRight);
    let m = &placed(&b)[0];
    assert!(m.1[0].0 > m.1[1].0, "{m:?}");
    close(m.2.0, (m.1[0].0 + m.1[1].0) / 2.0, 0.001);
}

#[test]
fn a_measurement_snaps_to_a_point_as_near_on_the_screen_at_any_zoom() {
    let mut a = two();
    a.wheel_at((300.0, 200.0), -8.0);
    let scale = a.w().view.scale;
    assert!(scale > 1.5, "{scale}");
    let p = a.points()[1];
    let at = a.of(p.0, p.1);
    a.press("Measure");
    a.press("Distance");
    // 12 screen pixels off is off at this zoom, though it is near in the picture's own
    a.tap(at.0 + 12.0, at.1);
    let q = a.w().ruler.pending[0];
    assert!((q.x - p.0).abs() > 0.5, "{q:?} {p:?}");
}

#[test]
fn a_color_is_read_against_the_key_as_it_is_now() {
    let d = folder("wiring-key");
    let (mut a, t) = heatmap(true);
    let k = &t["calibration"]["anchors"];
    a.press("Detect grid");
    a.press("Read cells");
    let c = a.w().cell(1, 1).unwrap().clone();
    a.press("Measure");
    a.press("Color");
    let h = a.w().grid_handles().1;
    let at = |id: &str| h.iter().find(|m| m.id == id).map(|m| (m.x, m.y)).unwrap();
    a.click((at("hmx:1").0 + at("hmx:2").0) / 2.0, (at("hmy:1").1 + at("hmy:2").1) / 2.0);
    let read = |a: &App| a.w().measure_views()[0].note.clone().unwrap_or_default().trim_matches(['[', ']']).parse::<f64>().unwrap_or(f64::NAN);
    close(read(&a), c.value.unwrap(), 0.1);
    // the second value of the key at half its distance: every color stands twice as far from the first
    let (v1, v2) = (px(&k["kv1"]), px(&k["kv2"]));
    a.press("Calibrate");
    a.drag(v2, ((v1.0 + v2.0) / 2.0, v2.1));
    let twice = 100.0 + (c.value.unwrap() - 100.0) * 2.0;
    close(read(&a), twice, 3.0);
    a.calibrate();
    let csv = out(&mut a, &d, "CSV (.csv)");
    let line = csv.lines().find(|l| l.starts_with("colour,3")).unwrap_or_else(|| panic!("{csv}"));
    close(line.split(',').nth(1).unwrap().parse().unwrap(), twice, 3.0);
}

#[test]
fn a_crop_is_kept_by_the_undo_and_clears_the_places_to_check() {
    let mut a = two();
    a.0.state_mut().w.extraction.places.push(plottracer_app::places::LinePlace::new(plottracer_app::places::PlaceSort::ErrorBars, [200.0, 200.0], "look here"));
    a.press("Edit image (crop, rotate, flip, straighten)");
    a.press("Crop\u{2026}");
    a.pull((90.0, 90.0), (700.0, 450.0));
    one_step(&mut a, "a crop", |a| a.press("Apply crop"));
    assert!(a.w().extraction.places.is_empty());
}

// ------------------------------------------------------------------ several figures

/// Two figures of one document, both calibrated, the second in hand and all saved.
fn pair(name: &str) -> (App, std::path::PathBuf) {
    let at = folder(name).join("p.zip");
    let mut a = App::web_uncaptured("XY", &repo().join("samples/multipage-figures.pdf"));
    a.capture();
    a.calibrate_standard();
    a.tap(250.0, 175.0);
    a.press("+ Extract another graph");
    a.settle();
    a.capture();
    a.calibrate_standard();
    a.tap(250.0, 175.0);
    a.tap(400.0, 220.0);
    a.save_to(&at);
    (a, at)
}

#[test]
fn a_figure_that_is_calibrated_opens_in_pan_with_its_card_folded_and_one_that_is_not_asks_for_it() {
    let (mut a, _) = pair("wiring-pair");
    assert!(!a.greyed("Undo (Ctrl+Z)"));
    a.press("Previous figure");
    assert!(a.greyed("Undo (Ctrl+Z)"), "undo starts again with each figure");
    assert_eq!(a.mode(), plottracer_engine::tool_mode::ToolMode::Pan);
    assert!(a.shows("Unfold calibration"));
    assert!(!a.w().is_dirty(), "looking at another figure changes nothing");
    a.press("+ Extract another graph");
    a.settle();
    a.capture();
    a.press("Previous figure");
    a.press("Next figure");
    assert_eq!(a.mode(), plottracer_engine::tool_mode::ToolMode::Calibrate);
    assert!(!a.shows("Unfold calibration"));
}

#[test]
fn removing_a_figure_asks_takes_that_one_and_is_unsaved_work() {
    let (mut a, at) = pair("wiring-remove");
    a.0.state_mut().w.request_remove_figure();
    a.0.run_steps(3);
    assert!(a.asked(), "it is calibrated: that is work");
    a.say_yes();
    assert!(a.w().is_dirty() && !a.w().documents.figures.several());
    assert_eq!(a.points().len(), 1, "the second is gone, the first is in hand");
    a.save_to(&at);
    let mut b = App::web_empty();
    b.reopen(&at);
    assert_eq!(b.points().len(), 1);
    b.assert_silent("Figure 1 of");
}

#[test]
fn a_figure_named_and_another_begun_are_unsaved_work() {
    let (mut a, _) = pair("wiring-named");
    a.0.state_mut().w.draft_figure_name("Upper panel".into());
    a.0.state_mut().w.commit_figure_name();
    assert!(a.w().is_dirty());
    let (mut a, _) = pair("wiring-begun");
    a.tap(300.0, 200.0);
    a.press("+ Extract another graph");
    a.settle();
    assert!(a.w().is_dirty(), "the point in the figure before is in no file");
    a.press("Next PDF page");
    a.until("the second page", |a| a.has("Page 2 / 3"));
    assert!(a.w().is_dirty());
}

#[test]
fn a_series_color_typed_is_one_step() {
    let mut a = two();
    one_step(&mut a, "a color typed", |a| {
        a.press("Series color");
        a.type_in("Series color, hex", "#ff8800");
        a.key(Key::Escape);
    });
    assert_eq!(a.w().session.get_dataset_infos()[0].color, [255.0, 136.0, 0.0]);
}

#[test]
fn a_press_on_the_fitted_curve_opens_the_fit() {
    let mut a = App::web("XY");
    a.calibrate_standard();
    for (x, y) in [(550.0, 325.0), (650.0, 275.0), (740.0, 230.0)] {
        a.tap(x, y);
    }
    a.press("Curve Fit");
    a.press("Fit");
    a.fold();
    a.press("Pan");
    assert!(!a.shows("Refit") && !a.shows("Fit"));
    a.tap(600.0, 300.0);
    assert!(a.shows("Fit"), "its flyout is open");
}

#[test]
fn a_press_on_a_bar_s_missing_corner_asks_for_that_corner() {
    let mut a = App::web("Bar");
    a.calibrate_bars(4);
    a.tap(450.0, 250.0);
    a.pull((350.0, 400.0), (350.0, 220.0));
    let at = a.cell_at("Series 1 Value", 3);
    let n = a.points().len();
    assert!(a.sheet().cell(3, 2).tip.as_ref().unwrap().contains("missing corner next"));
    a.press_at(at, 1);
    a.tap(470.0, 400.0);
    assert_eq!(a.w().session.get_dataset().tuples_snapshot(), [Some(vec![Some(0), Some(n as i64)]), Some(vec![Some(1), Some(2)])]);
}

#[test]
fn a_data_area_that_is_not_the_axes_own_is_saved_and_a_color_with_its_three_numbers() {
    let at = folder("wiring-area").join("p.zip");
    let mut a = two();
    a.press("Calibrate");
    a.press("Data area");
    a.pull((80.0, 80.0), (420.0, 270.0));
    a.press("Measure");
    a.press("Color");
    let i = a.w().image.clone().unwrap();
    let k = (0..i.width * i.height).find(|k| k / i.width > 300 && { let c = &i.rgba[k * 4..]; c[0] != c[1] && c[1] != c[2] }).unwrap();
    let at_ink = a.of((k % i.width) as f64, (k / i.width) as f64);
    a.tap(at_ink.0, at_ink.1);
    let rgb = a.w().measures.list[0].rgb.unwrap();
    assert!(rgb[1] != rgb[2], "{rgb:?}");
    let was = kept(&mut a);
    a.save_to(&at);
    let mut b = App::web_empty();
    b.reopen(&at);
    same(&kept(&mut b), &was);
}

#[test]
fn a_map_measured_up_from_the_foot_reads_the_same_after_it_was_saved() {
    let at = folder("wiring-map").join("p.zip");
    let mut a = App::web("Area");
    a.mark_area((90.0, 150.0), (420.0, 450.0));
    a.tap(100.0, 300.0);
    a.tap(400.0, 300.0);
    a.say("30");
    a.calibrate();
    a.points_tool();
    a.tap(500.0, 150.0);
    let was = kept(&mut a);
    a.save_to(&at);
    let mut b = App::web_empty();
    b.reopen(&at);
    same(&kept(&mut b), &was);
    // and calibrated again in the window it was opened in
    for a in [&mut a, &mut b] {
        a.press("Calibrate");
        a.tap(400.0, 300.0);
        a.key(Key::ArrowRight);
        a.calibrate();
    }
    let (p, q) = (a.row(0), b.row(0));
    assert!(p.iter().zip(&q).all(|(p, q)| (p - q).abs() < 0.01), "{p:?} {q:?}");
}

#[test]
fn a_picture_of_the_figure_saved_is_not_the_project_saved() {
    let at = folder("wiring-shot").join("p.png");
    let mut a = two();
    if !driver::draws(&mut a.0) {
        return;
    }
    a.0.state_mut().dialogs.answer_with(Some(at.clone()));
    a.press("Export");
    a.press("PNG image (.png)");
    a.settle();
    assert!(at.exists() && a.w().is_dirty());
}

#[test]
fn a_figure_only_calibrated_is_not_removed_unasked() {
    let (mut a, _) = pair("wiring-only");
    a.press("+ Extract another graph");
    a.settle();
    a.capture();
    a.calibrate_standard();
    a.0.state_mut().w.request_remove_figure();
    a.0.run_steps(2);
    assert!(a.asked());
}

#[test]
fn a_crop_may_reach_past_the_height_of_a_wide_picture() {
    let mut a = App::web("XY");
    a.press("Edit image (crop, rotate, flip, straighten)");
    a.press("Crop\u{2026}");
    a.pull((330.0, 200.0), (1080.0, 500.0));
    a.press("Apply crop");
    let i = a.w().image.as_ref().unwrap();
    assert!((i.width as f64 - 750.0).abs() < 2.0 && (i.height as f64 - 300.0).abs() < 2.0, "{} {}", i.width, i.height);
}

#[test]
fn a_person_s_own_value_stays_with_its_cell_when_the_grid_changes_and_can_be_given_back() {
    let at = folder("wiring-own").join("p.zip");
    let (mut a, _) = heatmap(true);
    a.press("Read cells");
    let key = a.w().cell(2, 1).unwrap().value.unwrap();
    let c = a.0.get_by_label_contains("Cell C3 R2:").rect().center();
    a.press_at(c, 1);
    a.double("Value of C3 R2, picked cell");
    a.enter("400");
    let own = |a: &App| {
        use plottracer_engine::heatmap_run::CellSource;
        a.w().heatmap.cells.iter().filter(|c| c.source == CellSource::User).map(|c| (c.col, c.row, c.value.unwrap().round())).collect::<Vec<_>>()
    };
    assert_eq!(own(&a), [(2, 1, 400.0)]);
    a.press("Unfold calibration");
    a.press("+ Column boundary");
    assert_eq!(own(&a), [(2, 1, 400.0)]);
    a.save_to(&at);
    let mut b = App::web_empty();
    b.reopen(&at);
    assert_eq!(own(&b), own(&a));
    a.undo();
    assert_eq!(own(&a), [(2, 1, 400.0)]);
    // its own column merged with the next: the value is dropped, and that is said
    let h = a.w().grid_handles().1.iter().find(|m| m.id == "hmx:3").unwrap().clone();
    a.click(h.x, h.y);
    a.press("Remove");
    assert!(own(&a).is_empty() && a.w().heatmap.summary.contains("1 cell value you read was taken"), "{}", a.w().heatmap.summary);
    a.undo();
    a.press("Fold calibration");
    let c = a.0.get_by_label_contains("Cell C3 R2:").rect().center();
    if a.w().picked_cell() != Some((2, 1)) {
        a.press_at(c, 1);
    }
    a.press("Reset to key");
    assert!(own(&a).is_empty());
    close(a.w().cell(2, 1).unwrap().value.unwrap(), key, 0.01);
}

#[test]
fn a_row_named_names_that_row_all_along_and_no_other() {
    let (mut a, _) = heatmap(true);
    a.press("Read cells");
    a.double("Row 3 name");
    a.enter("mid");
    let named: Vec<(usize, usize)> = a.w().heatmap.cells.iter().filter(|c| c.y_label == "mid").map(|c| (c.col, c.row)).collect();
    assert_eq!(named, (0..5).map(|c| (c, 2)).collect::<Vec<_>>());
}

#[test]
fn a_column_or_a_row_is_picked_by_its_head_and_a_cell_is_put_down_again() {
    let (mut a, _) = heatmap(false);
    a.press("Read cells");
    let picked = |a: &App| a.w().heatmap.picked.clone();
    a.press("Column C5");
    assert_eq!(picked(&a), ["4,3", "4,2", "4,1", "4,0"], "{:?}", picked(&a));
    a.press("Row R2");
    assert_eq!(picked(&a), ["0,1", "1,1", "2,1", "3,1", "4,1"]);
    let at = a.0.get_by_label_contains("Cell C3 R2:").rect().center();
    a.press_at(at, 1);
    assert_eq!(picked(&a), ["2,1"]);
    a.press_at(at, 1);
    assert!(picked(&a).is_empty());
    let other = a.0.get_by_label_contains("Cell C5 R4:").rect().center();
    a.press_at(at, 1);
    a.press_with(other, egui::Modifiers::SHIFT);
    a.press_with(at, egui::Modifiers::SHIFT);
    assert_eq!(picked(&a), ["4,3"]);
}

// ------------------------------------------------------------------ the fit, the places, the grid lines

#[test]
fn a_fit_of_the_second_degree_is_one_and_undo_puts_its_controls_back() {
    let mut a = App::web("XY");
    a.calibrate_standard();
    // y = x * x / 10 at 0, 2, 5, 10
    for (x, y) in [(100.0, 250.0), (160.0, 244.0), (250.0, 212.5), (400.0, 100.0)] {
        a.tap(x, y);
    }
    a.press("Curve Fit");
    let list = a.0.get_by_role_and_label(Role::ComboBox, "Degree").rect().center();
    a.press_at(list, 1);
    let row = a.0.query_all_by_label("2").map(|n| n.rect().center()).min_by(|p, q| p.distance(list).total_cmp(&q.distance(list))).unwrap();
    a.press_at(row, 1);
    a.press("Fit");
    let c = a.w().analysis.fit.as_ref().unwrap().coefficients.clone();
    assert_eq!(c.len(), 3, "{c:?}");
    close(c[2], 0.1, 0.001);
    let model = a.w().analysis.controls.model.clone();
    a.choose("Model", "Exponential");
    a.press("Fit");
    assert_ne!(a.w().analysis.controls.model, model);
    a.undo();
    assert_eq!((a.w().analysis.controls.degree, a.w().analysis.controls.model.clone()), (2, model), "the controls are the fit's in hand");
}

#[test]
fn a_place_ticked_leaves_the_list_alone_and_a_press_on_one_goes_to_its_line() {
    use plottracer_app::places::{LinePlace, PlaceSort};
    let mut a = apart();
    let (p, q) = (a.points()[0], { a.pick_series(1); a.points()[1] });
    a.pick_series(0);
    let places = [LinePlace::new(PlaceSort::ErrorBars, [p.0, p.1], "the first"), LinePlace::new(PlaceSort::ErrorBars, [q.0, q.1], "the second")];
    plottracer_app::places::append_places(&mut a.0.state_mut().w.extraction.places, places.into());
    a.0.run_steps(3);
    let at = a.0.get_by_label_contains("the second").rect().center();
    a.press_at(at, 1);
    assert_eq!(a.w().session.get_active_dataset_index(), 1);
    let at = a.0.query_all_by_label("Checked").next().unwrap().rect().center();
    a.press_at(at, 1);
    assert_eq!(a.w().extraction.places.len(), 1);
    a.assert_says("the second");
    a.assert_silent("the first");
}

#[test]
fn a_mask_past_the_edge_ends_at_the_edge() {
    let mut a = App::web("XY");
    a.press("Legend: mark it, detect it, or mask an area");
    a.press("Mask an area");
    a.pull((900.0, 600.0), (1200.0, 700.0));
    let r = a.w().session.get_not_data_regions()[0].clone();
    let i = a.w().image.as_ref().unwrap();
    assert!((r.x + r.width - i.width as f64).abs() < 1.0, "{r:?} {}", i.width);
}

#[test]
fn grid_lines_removed_are_one_step_and_a_result_for_a_picture_gone_is_let_go() {
    let mut a = App::web("XY");
    a.calibrate_standard();
    let before = a.w().image.clone().unwrap();
    a.press("Grid Removal");
    a.press("Remove grid lines");
    a.until("the grid", |a| !a.w().grid_removal.is_working());
    a.key(Key::Escape);
    assert_ne!(a.w().image.as_ref().unwrap().rgba, before.rgba);
    a.undo();
    assert_eq!(a.w().image.as_ref().unwrap().rgba, before.rgba);
}

// ------------------------------------------------------------------ menus on the figure, and what a change of tool puts down

#[test]
fn the_menu_over_a_point_works_on_that_point_and_that_series() {
    let mut a = apart();
    a.right_click((500.0, 130.0));
    a.press("Delete point");
    assert_eq!(counts(&a), [2, 3]);
    a.assert_row(0, &[11.667, 8.667, 11.667, -3.333]);
    a.assert_row(1, &[15.0, 7.333, 13.333, -4.0]);
    a.right_click((550.0, 140.0));
    a.press("Edit value\u{2026}");
    a.enter("5");
    assert!(a.cells(1).contains(&"[5]".to_string()) && a.cells(0)[0] == "11.67", "{}", table(&mut a));
    a.pick_series(1);
    a.right_click((500.0, 310.0));
    a.press("Delete series \u{201c}Series 2\u{201d}");
    if a.asked() {
        a.say_yes();
    }
    assert_eq!(counts(&a), [2]);
    assert_eq!(a.w().session.get_dataset_infos()[0].name, "Series 1");
}

#[test]
fn another_tool_puts_down_what_was_half_done_with_the_last() {
    let mut a = two();
    a.press("Measure");
    a.press("Distance");
    a.tap(500.0, 300.0);
    assert_eq!(a.w().ruler.pending.len(), 1);
    a.press(SELECT);
    assert!(a.w().ruler.pending.is_empty());
    a.press("Edit image (crop, rotate, flip, straighten)");
    a.press("Crop\u{2026}");
    a.pull((330.0, 200.0), (800.0, 500.0));
    assert!(a.w().image_editing.crop_rect.is_some());
    a.press("Pan");
    assert!(a.w().image_editing.crop_rect.is_none() && !a.w().image_editing.crop_armed);
}

#[test]
fn a_measurement_deleted_by_its_cross_is_that_one() {
    let mut a = two();
    a.press("Measure");
    a.press("Distance");
    for x in [500.0, 560.0] {
        a.tap(x, 300.0);
        a.tap(x, 340.0);
    }
    let was = placed(&a);
    let at = a.0.query_all_by_role_and_label(Role::Button, "Delete").map(|n| n.rect().center()).max_by(|p, q| p.y.total_cmp(&q.y)).unwrap();
    a.press_at(at, 1);
    assert_eq!(placed(&a), was[..1]);
}

#[test]
fn a_figure_is_not_left_while_a_reading_of_it_is_under_way() {
    use plottracer_app::extraction::RunKind;
    let (mut a, _) = pair("wiring-busy");
    a.0.state_mut().w.ask_run(RunKind::Trace);
    a.0.state_mut().w.switch_to_figure(0);
    assert_eq!(a.w().documents.figures.active, 1);
    a.until("the trace", |a| !a.w().extraction.busy());
}

#[test]
fn another_program_s_project_opened_over_work_is_clean() {
    let d = folder("wiring-foreign");
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(repo().join("golden/data/engine_import_registry.json")).unwrap()).unwrap();
    let mut opened = 0;
    for (i, c) in v["cases"].as_array().unwrap().iter().filter(|c| c["fn"] == "identify").enumerate() {
        let Ok(bytes) = plottracer_engine::base64::base64_to_bytes(c["input"][0].as_str().unwrap()) else { continue };
        let at = d.join(format!("{i}.bin"));
        std::fs::write(&at, bytes).unwrap();
        let mut a = two();
        a.open_by("Open Project", &at);
        if a.w().error.is_some() || a.w().documents.picker.is_some() {
            continue;
        }
        assert!(!a.w().is_dirty(), "case {i}");
        assert!(a.w().measures.list.is_empty() && a.greyed("Undo (Ctrl+Z)"));
        opened += 1;
        if opened > 2 {
            break;
        }
    }
    assert!(opened > 0);
}

#[test]
fn the_key_s_marker_moves_the_picked_cell_and_no_other() {
    let (mut a, _) = heatmap(false);
    a.press("Read cells");
    let was = a.w().heatmap.cells.iter().map(|c| ((c.col, c.row), c.value)).collect::<Vec<_>>();
    let at = a.0.get_by_label_contains("Cell C4 R2:").rect().center();
    a.press_at(at, 1);
    let k = a.w().key_cursor().unwrap();
    let here = |t: f64| (k.from.x + (k.to.x - k.from.x) * t, k.from.y + (k.to.y - k.from.y) * t);
    a.drag(here(k.t), here(0.9));
    for ((at, v), c) in was.iter().zip(&a.w().heatmap.cells) {
        assert_eq!(c.value != *v, *at == (3, 1), "{at:?}");
    }
}

#[test]
fn a_key_told_to_be_logarithmic_reads_the_color_between_its_values_as_one() {
    let (mut a, t) = heatmap(false);
    let k = &t["calibration"]["anchors"];
    // halfway between the two printed values, 100 and 200
    let (v1, v2) = (px(&k["kv1"]), px(&k["kv2"]));
    a.press("Measure");
    a.press("Color");
    a.click((v1.0 + v2.0) / 2.0, (px(&k["k1"]).1 + px(&k["k2"]).1) / 2.0);
    let read = |a: &App| a.w().measure_views()[0].note.clone().unwrap_or_default().trim_matches(['[', ']']).parse::<f64>().unwrap_or(f64::NAN);
    close(read(&a), 150.0, 2.0);
    a.press("Read cells");
    a.press("Unfold calibration");
    let log = a.0.query_all_by_role_and_label(Role::CheckBox, "Log").map(|n| n.rect().center()).max_by(|p, q| p.y.total_cmp(&q.y)).unwrap();
    a.press_at(log, 1);
    if !a.calibrated() {
        a.calibrate();
    }
    close(read(&a), 141.4, 2.0);
}

#[test]
fn a_change_of_type_lets_go_of_a_measurement_half_placed() {
    let mut a = App::web("XY");
    a.press("Measure");
    a.press("Distance");
    a.tap(500.0, 300.0);
    a.pick_type("XY", "Bar");
    if a.asked() {
        a.say_yes();
    }
    assert_eq!(a.w().config_id, "bar");
    assert!(a.w().ruler.pending.is_empty());
}

// ------------------------------------------------------------------ data extraction

/// The stress-strain curve with its own axes.
fn curve() -> App {
    let mut a = App::web("XY");
    let (tl, br) = (a.of(68.0, 39.0), a.of(885.0, 637.0));
    a.mark_area(tl, br);
    a.tap(tl.0, br.1);
    a.say("0");
    a.tap(br.0, br.1);
    a.say("15");
    a.say("0");
    a.tap(tl.0, tl.1);
    a.say("60");
    a.calibrate();
    a
}

/// A pixel in the middle of the curve's stroke at this column.
fn on_ink(a: &App, x: usize) -> (f64, f64) {
    let i = a.w().image.clone().unwrap();
    let dark = |y: &usize| { let at = (y * i.width + x) * 4; i.rgba[at] < 60 && i.rgba[at + 2] > 90 };
    let y = (100..600).find(dark).unwrap();
    (x as f64, y as f64 + 1.0)
}

#[test]
fn every_reading_off_the_picture_is_one_step() {
    let mut a = curve();
    let p = on_ink(&a, 450);
    one_step(&mut a, "a region filled", |a| {
        a.tool("Fill a region");
        a.set("Color distance threshold", "60");
        a.click(p.0, p.1);
    });
    let mut a = curve();
    a.tool("Color trace");
    one_step(&mut a, "a color picked for an empty series", |a| {
        a.press("Pick from image");
        a.click(p.0, p.1);
    });
    one_step(&mut a, "the series' color picked off the figure", |a| {
        a.press("Series color");
        a.press("Take this series\u{2019} color from the image");
        a.click(300.0, 300.0);
    });
}

#[test]
fn a_line_split_is_one_step() {
    let mut a = apart();
    a.pick_series(1);
    a.tap(600.0, 330.0);
    a.pick_series(0);
    a.tool("Split a line");
    one_step(&mut a, "a line split", |a| a.tap(550.0, 320.0));
    assert_eq!(counts(&a), [3, 3, 2]);
}

#[test]
fn the_levels_between_are_filled_in_and_filled_in_again_when_one_is_corrected() {
    let mut a = App::web("Contour");
    a.calibrate_standard();
    for (k, y) in [120.0, 160.0, 200.0, 240.0].into_iter().enumerate() {
        if k > 0 {
            a.press("+ Add");
            a.points_tool();
        }
        // as close together as the points of a line found
        let points: Vec<(f64, f64)> = (0..150).map(|i| (110.0 + 4.0 * i as f64, y)).collect();
        let w = &mut a.0.state_mut().w;
        w.session.add_segment_fill_points(&points);
        w.commit();
    }
    let levels = |a: &App| (0..4).map(|i| a.w().session.get_contour_level(i).map(|l| l.value)).collect::<Vec<_>>();
    a.pick_series(0);
    a.type_in("Level", "1");
    a.pick_series(1);
    a.type_in("Level", "2");
    a.pick_series(3);
    a.type_in("Level", "4");
    a.tool("Find lines");
    one_step(&mut a, "the level between", |a| a.press("Fill in the other levels"));
    assert_eq!(levels(&a), [Some(1.0), Some(2.0), Some(3.0), Some(4.0)]);
    // what was filled in is no reading: it follows when a level is corrected
    a.pick_series(1);
    a.type_in("Level", "3");
    a.pick_series(3);
    a.type_in("Level", "7");
    a.tool("Find lines");
    a.press("Fill in the other levels");
    assert_eq!(levels(&a), [Some(1.0), Some(3.0), Some(5.0), Some(7.0)]);
}

#[test]
fn scattered_points_are_read_one_for_each_marker_where_a_curve_is_the_rule() {
    let mut a = App::web_over("Polar", &repo().join("samples/scatter-crosslink-modulus.png"));
    let (tl, br) = (a.of(78.0, 40.0), a.of(875.0, 636.0));
    a.mark_area(tl, br);
    a.tap(tl.0, br.1);
    a.tap(tl.0 + 300.0, br.1);
    a.say_all(&["10", "0"]);
    a.tap(tl.0 + 600.0, br.1);
    a.say("20");
    a.calibrate();
    a.tool("Color trace");
    a.choose("Shape", "Scattered points");
    a.trace("#1f4e79", "60");
    assert!((24..=28).contains(&a.points().len()), "{}", a.points().len());
}

#[test]
fn bars_held_back_and_added_are_one_step() {
    let t = truth("bar-grouped-viability");
    let mut a = App::over("Bar", "bar-grouped-viability");
    let k = &t["calibration"]["anchors"];
    let far = a.w().image.as_ref().unwrap().width as f64 - 15.0;
    a.mark((px(&k["p1"]).0, px(&k["p2"]).1), (far, px(&k["p1"]).1));
    a.walk_anchors(&t);
    a.calibrate();
    a.trace("#1f4e79", "60");
    assert_eq!((a.w().extraction.said.held_back.len(), a.w().session.get_tuple_rows(None).len()), (1, 4));
    one_step(&mut a, "the bar held back", |a| a.press("Add it anyway"));
    assert_eq!(a.w().session.get_tuple_rows(None).len(), 5);
}

#[test]
fn the_picture_beside_a_picked_color_is_of_the_place_it_was_picked() {
    let mut a = curve();
    let p = on_ink(&a, 700);
    a.tool("Color trace");
    a.press("Pick from image");
    a.click(p.0, p.1);
    let c = a.w().color_crop().unwrap();
    let m = (c.height / 2 * c.width + c.width / 2) * 4;
    let hex: String = c.rgba[m..m + 3].iter().map(|v| format!("{v:02x}")).collect();
    assert_eq!(a.w().extraction.inputs.color.to_lowercase(), format!("#{hex}"));
    assert!(c.rgba[m] < 60);
}

#[test]
fn what_a_tool_had_to_say_goes_when_another_tool_is_taken() {
    let mut a = curve();
    a.tool("Fill a region");
    a.set("Color distance threshold", "1");
    a.click(5.0, 5.0);
    assert!(a.w().extraction.fill_error.is_some());
    a.tool("Color trace");
    a.type_in("Color", "#00ff00");
    a.set("Tolerance", "5");
    a.press("Trace");
    a.until("the trace", |a| !a.w().extraction.busy());
    assert!(a.w().extraction.said.info.is_some());
    a.press("Pan");
    assert_eq!(a.w().extraction.said.info, None);
}

#[test]
fn a_boundary_can_be_taken_away_while_three_are_left_and_the_last_two_can_not() {
    let (mut a, _) = heatmap(false);
    let left = |a: &App| a.w().shown_grid().unwrap().x_dividers.len();
    while left(&a) > 2 {
        let n = left(&a);
        a.0.state_mut().w.heatmap.boundary = Some("hmx:1".into());
        a.0.run_steps(2);
        assert!(!a.greyed("Remove"), "{n} left");
        let marked: Vec<_> = a.w().grid_handles().0.into_iter().filter(|g| g.selected == Some(true)).filter_map(|g| g.marker_id).collect();
        assert_eq!(marked, ["hmx:1"], "the one picked is the one marked on the figure");
        a.press("Remove");
        assert_eq!(left(&a), n - 1);
    }
    a.0.state_mut().w.heatmap.boundary = Some("hmx:1".into());
    a.0.run_steps(2);
    assert!(a.greyed("Remove"));
}

#[test]
fn a_key_does_not_open_what_the_rail_has_greyed() {
    let mut a = App::web("Box Plot");
    a.calibrate_bars(4);
    for y in [450.0, 400.0, 350.0, 300.0, 250.0] {
        a.tap(150.0, y);
    }
    let was = a.w().mode;
    assert!(a.w().session.get_dataset_infos()[0].point_count > 0);
    a.key(Key::Num6);
    assert_eq!(a.w().mode, was, "a box has no error bars");
}

#[test]
fn a_grid_laid_over_a_logarithmic_key_is_not_said_to_have_moved() {
    let (mut a, _) = heatmap(false);
    a.press("Read cells");
    a.press("Unfold calibration");
    let log = a.0.query_all_by_role_and_label(Role::CheckBox, "Log").map(|n| n.rect().center()).max_by(|p, q| p.y.total_cmp(&q.y)).unwrap();
    a.press_at(log, 1);
    a.calibrate();
    assert_eq!(a.w().session.get_options().get("isLogValue").map(String::as_str), Some("true"));
    if !a.has("Overlay even grid") {
        a.press("Unfold calibration");
    }
    a.shot("wiring-log-key");
    a.press("Overlay even grid");
    assert_eq!(a.w().heatmap_axis_moved(), None);
}

/// A map's length is measured from the picture's own height when the origin is at the bottom: a figure that was saved
/// has to know it again, or its next calibration turns every y.
#[test]
fn a_map_saved_and_opened_calibrates_again_as_it_did() {
    let d = folder("wiring-map-again");
    let mut a = App::web("Area");
    a.mark_area((90.0, 150.0), (420.0, 450.0));
    a.tap(100.0, 300.0);
    a.tap(400.0, 300.0);
    a.say("30");
    a.calibrate();
    a.points_tool();
    a.tap(200.0, 180.0);
    let at = d.join("map.plottracer");
    a.save_to(&at);
    // the same end moved as far, in the window it was made in and in one that opened it
    let again = |a: &mut App| {
        a.press("Calibrate");
        let p = a.w().session.get_placed_points().get("p2").map(|p| (p.px, p.py)).unwrap();
        a.drag(p, (p.0 + 40.0, p.1));
        a.assert_says("Not calibrated");
        a.calibrate();
        a.row(0)
    };
    let want = again(&mut a);
    let mut b = App::web("XY");
    b.open_by("Open Project", &at);
    for (got, want) in again(&mut b).into_iter().zip(want) {
        close(got, want, 1e-6);
    }
}

#[test]
fn a_series_is_picked_from_the_card_s_own_list() {
    let mut a = apart();
    a.pick_series(0);
    a.tool("Find lines");
    a.press("Pick another series");
    let at = a.0.query_all_by_role_and_label(Role::Button, "Series 2").map(|n| n.rect().center()).max_by(|p, q| p.x.total_cmp(&q.x));
    a.press_at(at.unwrap(), 1);
    assert_eq!(a.w().session.get_active_dataset_index(), 1);
}

#[test]
fn what_a_reading_of_the_last_figure_found_is_not_said_of_the_next() {
    use plottracer_app::extraction::RunKind;
    let mut a = two();
    let img = plottracer_app::raster::Raster::open(&repo().join("samples/polar-diffusion-rate.png")).unwrap();
    let w = &mut a.0.state_mut().w;
    w.extraction.inputs.color = "#00ff00".into();
    w.ask_run(RunKind::Trace);
    w.follow_run(|| {});
    assert!(w.extraction.busy());
    w.open_image(std::sync::Arc::new(img), "another.png".into());
    a.until("the trace", |a| !a.w().extraction.busy());
    assert_eq!(a.w().extraction.said.info, None);
}

#[test]
fn what_is_left_out_of_an_export_names_the_document_a_figure_came_from() {
    let (a, _) = pair("wiring-left-out");
    assert_eq!(a.w().export_content().has_source_document, a.w().documents.source.is_some());
    let a = App::opened("XY", &repo().join("fixtures/engine/vector/labels-linear.pdf"));
    assert!(a.w().export_content().has_source_document);
}

#[test]
fn a_cell_picked_in_a_column_taken_back_is_picked_no_more() {
    let (mut a, _) = heatmap(false);
    a.press("Read cells");
    a.press("Unfold calibration");
    a.press("+ Column boundary");
    a.press("Fold calibration");
    // in a wide font the sixth column has to be scrolled to
    let table = a.0.get_by_label_contains("Cell C2 R1:").rect().center();
    a.0.hover_at(table);
    a.0.event(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(-600.0, 0.0), modifiers: egui::Modifiers::NONE, phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel });
    a.0.run_steps(30);
    let at = a.0.get_by_label_contains("Cell C6 R1:").rect().center();
    a.press_at(at, 1);
    assert_eq!(a.w().heatmap.picked, ["5,0"]);
    a.undo();
    assert!(a.w().heatmap.picked.is_empty(), "there are five columns");
}

#[test]
fn a_name_opened_and_left_as_it_was_is_no_step() {
    let (mut a, _) = heatmap(true);
    a.press("Read cells");
    a.double("Row 3 name");
    a.enter("mid");
    a.double("Row 3 name");
    a.enter("mid");
    a.undo();
    assert!(a.w().heatmap.cells.iter().all(|c| c.y_label != "mid"));
}

#[test]
fn geometry_that_can_not_be_computed_is_said_of_the_series_in_hand() {
    let mut a = apart();
    a.pick_series(1);
    a.press("Geometry");
    a.press("Compute");
    a.pick_series(1);
    a.points_tool();
    for x in [550.0, 500.0] {
        a.tap(x, if x > 510.0 { 320.0 } else { 310.0 });
        a.key(Key::Delete);
    }
    assert_eq!(a.points().len(), 1);
    assert!(a.w().geometry_stale().expect("it is said").starts_with("Series 2"));
}

#[test]
fn the_rows_found_are_held_against_the_rows_said() {
    let (mut a, _) = heatmap(true);
    a.press("Detect grid");
    let said = a.w().heatmap.note.as_ref().unwrap().0.clone();
    assert!(said.contains("5 columns, matching the 4") && said.contains("4 rows, matching the 3"), "{said}");
}

// ------------------------------------------------------------------ the rail

#[test]
fn a_card_closed_by_its_button_gives_back_the_tool_before_it() {
    let mut a = two();
    a.press(SELECT);
    assert_eq!(a.mode(), ToolMode::Select);
    a.press("Measure");
    assert_eq!(a.mode(), ToolMode::Measure);
    a.press("Measure");
    assert_eq!(a.mode(), ToolMode::Select);
    // another way of leaving it first: the tool before is the one before this card, not an older one
    a.press("Pan");
    a.press("Measure");
    a.press("Measure");
    assert_eq!(a.mode(), ToolMode::Pan);
}

#[test]
fn the_ways_of_selecting_fold_out_at_the_second_press_and_in_at_the_third() {
    let mut a = two();
    for open in [false, true, false, true] {
        a.press(SELECT);
        assert_eq!(a.w().canvas.select_open, open);
    }
}

/// AltGr types characters, and reports itself as Ctrl with Alt.
#[test]
fn the_keys_names_come_with_alt_alone() {
    use egui::{Event, Modifiers};
    let mut a = App::web("XY");
    let alt_gr = Modifiers { ctrl: true, command: true, ..Modifiers::ALT };
    for (held, shown) in [(alt_gr, false), (Modifiers { shift: true, ..Modifiers::ALT }, false), (Modifiers::ALT, true)] {
        a.0.event_modifiers(Event::ModifiersChanged(held), held);
        a.0.step();
        a.0.event(Event::ModifiersChanged(Modifiers::NONE));
        a.0.run_steps(2);
        assert_eq!(plottracer_app::keys::tips_shown(&a.0.ctx), shown, "{held:?}");
    }
}

#[test]
fn there_is_nothing_to_clear_where_there_is_no_point() {
    let mut a = App::web("XY");
    a.calibrate_standard();
    assert!(a.greyed("Clear all points in the active series"));
    a.tap(300.0, 200.0);
    assert!(!a.greyed("Clear all points in the active series"));
}

#[test]
fn a_step_picked_puts_the_last_handle_down() {
    let mut a = App::web("XY");
    a.calibrate_only();
    a.press("Calibrate");
    a.pull((400.0, 250.0), (410.0, 250.0));
    a.tap(410.0, 250.0);
    a.assert_says("Not calibrated");
    let x2 = |a: &App| a.w().session.get_placed_points().get("x2").map(|p| (p.px, p.py));
    assert_eq!(a.w().active_handle.as_deref(), Some("x2"));
    let was = x2(&a);
    a.press("X1");
    a.key(Key::ArrowRight);
    assert_eq!(x2(&a), was);
}

#[test]
fn a_setting_for_the_contour_labels_reaches_the_tool_that_reads_them() {
    let mut a = App::web("Contour");
    assert!(a.w().extraction.inputs.read_contour_labels);
    a.press("Settings");
    a.tick(Role::CheckBox, "Read contour labels");
    a.key(Key::Escape);
    assert!(!a.w().extraction.inputs.read_contour_labels);
}

#[test]
fn a_place_gone_to_stays_in_view_when_the_window_is_resized() {
    let mut a = two();
    a.0.state_mut().w.fit();
    a.0.state_mut().w.center_on(100.0, 100.0, 3.0);
    a.0.run_steps(2);
    let was = a.w().view;
    a.0.set_size(egui::vec2(1500.0, 900.0));
    a.0.run_steps(3);
    assert_eq!(a.w().view.scale, was.scale);
}

#[test]
fn the_zoom_menu_goes_in_and_out() {
    let mut a = App::web("XY");
    let scale = |a: &App| a.w().view.scale;
    let was = scale(&a);
    let menu = |a: &mut App, row: &str| {
        let name = format!("Zoom {}%", (a.w().view.scale * 100.0).round());
        a.press(&name);
        let at = a.0.get_by_label_contains(row).rect().center();
        a.press_at(at, 1);
        a.key(Key::Escape);
    };
    menu(&mut a, "Zoom Out");
    close(scale(&a), was * 0.8, 1e-9);
    menu(&mut a, "Zoom In");
    close(scale(&a), was, 1e-9);
}

#[test]
fn the_challenge_asks_before_it_takes_unsaved_work_and_its_rounds_have_nothing_to_undo() {
    let dir = folder("wiring-game");
    let mut a = two();
    a.0.state_mut().use_config_dir(dir);
    a.press("Help (F1)");
    a.press("Take The Trace Challenge");
    assert!(a.has("Cancel") && a.w().challenge.phase.is_none(), "it asks");
    a.press("Cancel");
    assert_eq!(a.points().len(), 2);
    a.press("Help (F1)");
    a.press("Take The Trace Challenge");
    a.say_yes();
    a.press("Start the challenge");
    assert!(a.greyed("Undo (Ctrl+Z)"));
    // a round starts calibrated: its first point taken back leaves it so
    let i = a.w().image.clone().unwrap();
    a.click(i.width as f64 * 0.4, i.height as f64 * 0.4);
    if !a.greyed("Undo (Ctrl+Z)") {
        a.undo();
    }
    assert!(a.calibrated() && a.w().session.get_dataset_infos().iter().all(|d| d.point_count == 0));
}

/// Bars are drawn in any order: which is which is told by where they stand.
#[test]
fn a_round_of_bars_drawn_from_the_right_is_scored_as_one_drawn_from_the_left() {
    let dir = folder("wiring-bars-game");
    let mut a = App::web_empty();
    a.0.state_mut().use_config_dir(dir.clone());
    let at = (0..500)
        .find_map(|seed: u32| {
            std::fs::write(dir.join("challenge-seed.json"), seed.to_string()).unwrap();
            let w = &mut a.0.state_mut().w;
            w.start_challenge();
            w.challenge.rounds().iter().position(|r| *r == "bar-grouped")
        })
        .expect("a game with the bars in it");
    let mut heights = Vec::new();
    for turn in 0..2 {
        let w = &mut a.0.state_mut().w;
        w.start_challenge();
        w.begin_challenge();
        for _ in 0..at {
            w.finish_round();
            w.next_round();
        }
        a.0.run_steps(3);
        if turn == 1 {
            let base = px(&truth("bar-grouped-viability")["calibration"]["anchors"]["p1"]).1;
            for (i, y) in heights.iter().enumerate().rev() {
                let x = 150.0 + 60.0 * i as f64;
                a.0.state_mut().w.session.add_bar_detect_boxes(&[((x, *y), (x + 20.0, base))]);
            }
        }
        let w = &mut a.0.state_mut().w;
        w.finish_round();
        heights = w.challenge.reveal.clone().unwrap().curves.iter().map(|c| c[0].1).collect();
    }
    let s = a.w().challenge.scores.last().unwrap();
    assert!(heights.len() > 2 && s.breakdown.misses == 0 && s.penalty_seconds < 0.5, "{s:?} {heights:?}");
}

#[test]
fn a_type_whose_corner_is_always_shared_offers_no_box_for_it() {
    assert!(App::web("XY").has(SHARED));
    App::web("XY").assert_says("the same point");
    App::web("Heatmap").assert_silent("the same point");
}

#[test]
fn a_length_and_an_area_are_kept_without_a_name_nobody_gave() {
    let mut a = App::web("XY");
    a.press("Measure");
    a.press("Area");
    for (x, y) in [(300.0, 300.0), (400.0, 300.0), (400.0, 380.0)] {
        a.tap(x, y);
    }
    a.key(Key::Enter);
    assert_eq!(a.w().measures.list.iter().map(|m| m.label.as_str()).collect::<Vec<_>>(), [""]);
}

#[test]
fn a_damaged_project_of_several_figures_says_so_as_one_of_a_single_figure_does() {
    let (_, at) = pair("wiring-damaged");
    let mut bytes = std::fs::read(&at).unwrap();
    // the checksum of the project's own text, in both places the archive keeps it
    let mut changed = 0;
    for (sign, sum, name) in [(&b"PK\x03\x04"[..], 14, 30), (&b"PK\x01\x02"[..], 16, 46)] {
        for i in 0..bytes.len() - 60 {
            if bytes[i..].starts_with(sign) && bytes[i + name..].starts_with(b"project.json") {
                bytes[i + sum] ^= 0xff;
                changed += 1;
            }
        }
    }
    assert_eq!(changed, 2);
    std::fs::write(&at, bytes).unwrap();
    let mut a = App::web_empty();
    a.reopen(&at);
    assert_eq!(a.points().len(), 2, "what can be read is there");
    let said = a.w().notice.clone().unwrap_or_default();
    assert!(said.contains("This project file is damaged"), "{said:?}");
}
