//! Today's cases for Curve Fit, Geometry and Grid Removal.
mod driver;
mod web;
use driver::*;
use egui::accesskit::Role;
use egui::Key;
use web::folder;

fn line() -> App {
    let mut a = App::web("XY");
    a.calibrate_standard();
    for (x, y) in [(100.0, 235.0), (130.0, 205.0), (160.0, 175.0), (190.0, 145.0)] {
        a.tap(x, y);
    }
    a
}

#[test]
fn an_exact_line_is_fitted_cleared_and_comes_back_with_its_project() {
    let at = folder("fit").join("p.zip");
    let mut a = line();
    a.press("Curve Fit");
    a.press("Fit");
    for t in ["y = 1.0000 + 2.0000\u{b7}x", "n = 4"] {
        a.assert_says(t);
    }
    a.fold();
    a.save_to(&at);
    a.press("Curve Fit");
    a.press("Clear");
    a.assert_silent("n = 4");
    a.press("Curve Fit");
    a.reopen(&at);
    a.press("Curve Fit");
    for t in ["y = 1.0000 + 2.0000\u{b7}x", "n = 4"] {
        a.assert_says(t);
    }
    assert_eq!(a.w().analysis.controls.degree, 1);
}

#[test]
fn a_model_with_no_degree_has_no_degree_box_and_one_the_data_cannot_bear_is_refused() {
    let mut a = line();
    a.press("Curve Fit");
    assert_eq!(a.count(Role::ComboBox, "Degree"), 1);
    a.choose("Model", "Exponential");
    assert_eq!(a.count(Role::ComboBox, "Degree"), 0);
    a.press("Fit");
    a.assert_says("e^");
    a.assert_says("n = 4");
    a.press("Clear");
    a.choose("Model", "Logarithmic");
    a.press("Fit");
    a.assert_says("greater than zero");
    a.assert_silent("n = 4");
}

#[test]
fn a_flat_series_has_no_r_squared_and_says_why() {
    let mut a = App::web("XY");
    a.calibrate_standard();
    for x in [100.0, 130.0, 160.0, 190.0] {
        a.tap(x, 175.0);
    }
    a.press("Curve Fit");
    a.press("Fit");
    a.assert_says("R\u{b2} = -");
    a.assert_says("every value in this series is the same");
    a.assert_says("RMS = ");
}

#[test]
fn a_fit_that_did_not_settle_says_so_in_the_file_too() {
    let at = folder("unsettled").join("f.csv");
    let mut a = App::web("XY");
    a.calibrate_standard();
    for (x, y) in [(100.0, 115.0), (130.0, 235.0), (160.0, 235.0), (190.0, 115.0)] {
        a.tap(x, y);
    }
    a.press("Curve Fit");
    a.choose("Model", "Gaussian");
    a.press("Fit");
    a.assert_says("did not settle");
    a.fold();
    a.export("CSV (.csv)", &at);
    let csv = std::fs::read_to_string(at).unwrap();
    let mut lines = csv.lines().skip_while(|l| !l.starts_with("series,"));
    assert!(lines.nth(1).unwrap().ends_with(",no"), "{csv}");
    assert!(csv.contains("Fitted curve - Series 1 (did not settle)"));
}

#[test]
fn a_range_leaves_out_the_points_beyond_it() {
    let mut a = line();
    a.press("Curve Fit");
    a.tick(Role::CheckBox, "Restrict");
    a.type_in("X min", "0");
    a.type_in("X max", "1.5");
    a.press("Fit");
    a.assert_says("n = 2");
}

fn two() -> App {
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.tap(130.0, 250.0);
    a.tap(220.0, 190.0);
    a.press("Geometry");
    a
}

fn closed(a: &App) -> bool {
    use egui_kittest::kittest::{NodeT, Queryable};
    a.0.get_by_role_and_label(Role::CheckBox, "Closed curve").accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)
}

#[test]
fn geometry_reads_length_and_area_and_follows_the_points() {
    let mut a = two();
    a.press("Compute");
    a.assert_says("Arc length = 5.00000");
    a.assert_says("Area under curve = 6.00000");
    a.tick(Role::CheckBox, "Closed curve");
    a.press("Compute");
    a.assert_says("Enclosed area");
    a.fold();
    a.points_tool();
    a.tap(310.0, 130.0);
    a.assert_silent("Arc length = 5.00000");
    a.assert_says("Arc length = ");
}

#[test]
fn a_closed_curve_belongs_to_its_series_and_to_its_figure() {
    let mut a = two();
    a.tick(Role::CheckBox, "Closed curve");
    a.press("Compute");
    a.fold();
    a.tool("+ Add");
    a.press("Geometry");
    assert!(!closed(&a));
    a.fold();
    a.pick_series(0);
    a.press("Geometry");
    assert!(closed(&a));
    a.fold();
    // another figure begins with neither its box nor the fit's controls
    a.press("Curve Fit");
    a.choose("Model", "Gaussian");
    a.fold();
    a.open_by("Open Image", &repo().join("samples/xy-stress-strain.png"));
    if a.has("OK") {
        a.press("OK");
        a.settle();
    }
    a.capture();
    a.calibrate_only();
    a.press("Geometry");
    assert!(!closed(&a));
    a.press("Curve Fit");
    assert_eq!(a.count(Role::ComboBox, "Degree"), 1, "the straight line again");
}

#[test]
fn one_point_has_no_geometry_and_says_so() {
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.tap(100.0, 250.0);
    a.press("Geometry");
    a.press("Compute");
    a.assert_says("at least 2 points");
    a.assert_silent("Arc length = ");
}

#[test]
fn bars_have_neither_a_fit_nor_a_geometry() {
    let mut a = App::web("Bar");
    a.calibrate_bars(4);
    for t in ["Curve Fit", "Geometry"] {
        assert!(!a.shows(t) || a.greyed(t), "{t}");
    }
}

#[test]
fn grid_removal_needs_a_picture_only_and_leaves_the_view() {
    let a = App::web_empty();
    assert!(a.greyed("Grid Removal"));
    let mut a = App::web("XY");
    a.wheel_at((600.0, 400.0), -3.0);
    let was = (a.of(0.0, 0.0), a.w().view.scale);
    a.press("Grid Removal");
    a.set("Tolerance", "10");
    for _ in 0..2 {
        a.press("Remove grid lines");
        a.until("the grid", |a| !a.w().grid_removal.is_working());
    }
    assert_eq!((a.of(0.0, 0.0), a.w().view.scale), was);
    a.key(Key::Escape);
    assert!(!a.has("Remove grid lines"));
}
