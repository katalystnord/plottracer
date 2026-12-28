//! Today's cases for error bars, histograms, the axes' options, a change of graph type, names and Reset.
mod driver;
mod web;
use driver::*;
use egui::accesskit::Role;
use egui::Key;
use web::folder;

const ERRORS: &str = "Error bars (add to a traced series)";

fn one() -> App {
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.tap(400.0, 200.0);
    a
}

fn named(name: &str) -> App {
    let mut a = one();
    a.press(ERRORS);
    a.type_in("Name", name);
    a
}

/// The number under this heading in the first row.
fn under(a: &mut App, head: &str) -> f64 {
    let s = a.sheet();
    let c = s.columns.iter().position(|c| c.title.contains(head)).unwrap_or_else(|| panic!("no column {head}"));
    s.cell(0, c).text.parse().unwrap()
}

fn has_column(a: &mut App, head: &str) -> bool {
    a.sheet().columns.iter().any(|c| c.title.contains(head))
}

#[test]
fn a_cap_and_its_mirror_stand_on_the_point_s_own_row_and_the_point_stays() {
    let mut a = named("SD");
    let was = a.points();
    a.pull((400.0, 200.0), (400.0, 160.0));
    assert_eq!(a.points()[0], was[0], "the drag of a cap moved its point");
    close(under(&mut a, "SD upper"), 6.0, 0.05);
    close(under(&mut a, "SD lower"), 0.67, 0.05);
    assert_eq!((a.rows(), a.w().session.series_count()), (1, 1));
    assert!(!a.text().contains('\u{b1}'));
    // the mirrored one is a place to begin from
    a.pull((400.0, 240.0), (400.0, 285.0));
    assert!(under(&mut a, "SD lower") < 0.47);
    close(under(&mut a, "SD upper"), 6.0, 0.05);
    // the point deleted from the keys: its error goes with it
    a.points_tool();
    let at = a.cell_at("Series 1 X", 0);
    a.press_at(at, 1);
    a.key(Key::Delete);
    assert_eq!((a.rows(), a.points()), (0, vec![]));
    assert!(!has_column(&mut a, "SD upper"));
}

/// 3.5: an error's value typed in the table moves its cap on the figure.
#[test]
fn an_error_typed_in_the_table_moves_its_cap() {
    let mut a = named("SD");
    a.pull((400.0, 200.0), (400.0, 160.0));
    let point = a.points()[0];
    let caps = |a: &App| a.w().session.get_resolved_error_bars(0)[0].clone();
    let was = caps(&a);
    a.type_cell("Series 1 SD upper", 0, "7.5");
    close(under(&mut a, "SD upper"), 7.5, 0.01);
    assert_eq!(a.points()[0], point, "the point moved");
    assert_eq!(caps(&a).y_lower, was.y_lower, "the other end moved");
    // one step back
    a.0.key_press_modifiers(egui::Modifiers::COMMAND, Key::Z);
    a.0.run_steps(3);
    close(under(&mut a, "SD upper"), 6.0, 0.05);
    // an upper end under its point is none: it stays, and the reason is said
    a.type_cell("Series 1 SD upper", 0, "1");
    close(under(&mut a, "SD upper"), 6.0, 0.05);
    assert!(a.w().notice.as_deref().is_some_and(|n| n.contains("stands above its point")), "{:?}", a.w().notice);
}

/// Where one point has no error yet, its empty cell makes one.
#[test]
fn an_error_typed_in_an_empty_cell_makes_its_cap() {
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.tap(400.0, 200.0);
    a.tap(450.0, 250.0);
    a.press(ERRORS);
    a.type_in("Name", "SD");
    a.pull((400.0, 200.0), (400.0, 160.0));
    let s = a.sheet();
    let c = s.columns.iter().position(|c| c.title.contains("SD upper")).unwrap();
    assert_eq!(s.cell(1, c).text, "");
    a.type_cell("Series 1 SD upper", 1, "5");
    let s = a.sheet();
    close(s.cell(1, c).text.parse().unwrap(), 5.0, 0.01);
    // straight over its point
    let bar = a.w().session.get_resolved_error_bars(0)[1].clone();
    let (cap, point) = (a.w().session.get_dataset().all_points().last().unwrap().x, a.points()[1].0);
    close(cap, point, 0.01);
    assert!(bar.y_lower.is_none());
}

#[test]
fn a_cap_needs_a_point_under_the_press() {
    let mut a = named("SD");
    a.pull((420.0, 120.0), (420.0, 90.0));
    assert!(!has_column(&mut a, "SD upper"));
}

#[test]
fn the_name_is_asked_for_offered_and_never_chosen() {
    let mut a = App::web("XY");
    assert!(a.greyed(ERRORS));
    a.calibrate_standard();
    assert!(a.greyed(ERRORS));
    a.tap(400.0, 200.0);
    a.press(ERRORS);
    a.assert_says("drag from a data point out to its error cap");
    assert_eq!(a.w().error_bars.base_name, "");
    a.assert_says("Name the error as the figure");
    a.assert_silent("SD upper");
    a.type_in("Name", "95% CI");
    a.assert_says("95% CI upper");
    a.assert_says("95% CI lower");
    a.tool("+ Add");
    a.press(ERRORS);
    a.assert_says("lace the data points first");
    a.assert_silent("calibrate the axes to begin");
}

fn histogram() -> App {
    let mut a = App::web("Histogram");
    a.calibrate_standard();
    a
}

#[test]
fn a_bin_is_its_two_corners_in_either_order_and_half_a_bin_is_not_exported() {
    let d = folder("bins");
    let mut a = histogram();
    a.assert_says("new bin");
    a.tap(400.0, 175.0);
    let half = a.cells(0);
    assert!(half.iter().skip(1).all(|c| c == "-"), "{half:?}");
    a.tap(250.0, 175.0);
    let t: Vec<f64> = (1..4).map(|c| a.number(0, c)).collect();
    assert_eq!(t, [5.0, 10.0, 5.0]);
    a.tap(160.0, 220.0);
    let at = d.join("h.csv");
    a.export("CSV (.csv)", &at);
    let csv = std::fs::read_to_string(at).unwrap();
    let lines: Vec<&str> = csv.trim().lines().collect();
    assert_eq!((lines[0], lines.len()), ("bin start,bin end,value", 2));
    let p = d.join("h.zip");
    a.save_to(&p);
    let mut a = App::web_empty();
    a.reopen(&p);
    assert_eq!(a.w().config_id, "histogram");
    assert_eq!((1..4).map(|c| a.number(0, c)).collect::<Vec<_>>(), [5.0, 10.0, 5.0]);
}

#[test]
fn bins_have_a_slope_and_neither_a_fit_nor_a_geometry() {
    let mut a = histogram();
    for t in ["Curve Fit", "Geometry"] {
        assert!(!a.shows(t) || a.greyed(t), "{t}");
    }
    a.press("Measure");
    a.tap(350.0, 250.0);
    a.tap(450.0, 200.0);
    assert!(a.w().measure_views()[0].value.starts_with("slope"));
}

#[test]
fn a_log_axis_is_read_by_its_decades_and_can_be_chosen_after_calibrating() {
    let mut a = App::web("XY");
    a.tick(Role::CheckBox, "Common origin - X1 & Y1 are the same point");
    a.mark_area((100.0, 100.0), (400.0, 250.0));
    for (x, y, v) in [(100.0, 250.0, "0"), (400.0, 250.0, "10"), (100.0, 250.0, "1"), (100.0, 100.0, "1000")] {
        a.tap(x, y);
        a.say(v);
    }
    a.calibrate();
    assert_eq!(a.count(Role::CheckBox, "Log Y"), 0, "folded once calibrated");
    a.points_tool();
    a.tap(250.0, 200.0);
    let linear = a.row(0);
    assert!(linear[1] > 300.0);
    a.press("Unfold calibration");
    a.tick(Role::CheckBox, "Log Y");
    assert!(!a.calibrated());
    a.calibrate();
    assert_eq!(a.points().len(), 1);
    a.assert_row(0, &[5.0, 10.0]);
    assert_eq!(a.w().session.get_options().get("isLogY").map(String::as_str), Some("true"));
}

#[test]
fn a_change_of_type_keeps_what_both_types_share_and_can_be_undone() {
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.pick_type("XY", "Histogram");
    if a.asked() {
        a.say_yes();
    }
    assert!(a.calibrated() && a.w().config_id == "histogram");
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.tap(200.0, 200.0);
    a.tap(300.0, 150.0);
    a.pick_type("XY", "Bar");
    a.say_yes();
    assert!(!a.calibrated() && a.w().config_id == "bar" && a.points().is_empty());
    a.ctrl(Key::Z);
    assert!(a.calibrated() && a.w().config_id == "xy" && a.points().len() == 2);
}

#[test]
fn names_are_one_of_a_kind_and_never_blank() {
    let name = |a: &App| a.w().session.get_dataset_infos().into_iter().find(|i| i.active).unwrap().name;
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.type_in("Series name", "Series 2");
    a.press("+ Add");
    assert_eq!(name(&a), "Series 3");
    a.type_in("Series name", "Series 2");
    a.assert_says("already exists");
    assert_eq!(name(&a), "Series 3");
    a.type_in("Series name", "   ");
    a.assert_says("needs a name");
    assert_eq!(name(&a), "Series 3");
}

#[test]
fn reset_and_clear_ask_and_can_be_undone() {
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.tap(400.0, 175.0);
    a.tap(400.0, 100.0);
    a.press("Clear all points in the active series");
    a.assert_says("every point in the active series");
    a.say_yes();
    assert!(a.points().is_empty());
    a.ctrl(Key::Z);
    a.press("Reset calibration");
    a.assert_says("clears every data point");
    a.say_yes();
    assert!(a.points().is_empty() && !a.calibrated());
    a.ctrl(Key::Z);
    assert!(a.points().len() == 2 && a.calibrated());
}
