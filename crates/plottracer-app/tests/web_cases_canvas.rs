//! Today's cases for selecting, measuring and editing the picture.
mod driver;
mod web;
use driver::*;
use egui::accesskit::Role;
use egui::Key;
use egui_kittest::kittest::{NodeT, Queryable};
use plottracer_engine::tool_mode::ToolMode;
use web::folder;

const SELECT: &str = "Select - Rectangle: Click a point, or drag a box. Click for more modes; Del removes, arrows nudge.";

fn four() -> App {
    let mut a = App::web("XY");
    a.calibrate_standard();
    for (x, y) in [(200.0, 200.0), (250.0, 180.0), (320.0, 300.0), (360.0, 320.0)] {
        a.tap(x, y);
    }
    a
}

#[test]
fn a_click_picks_one_point_and_del_takes_that_one() {
    let mut a = App::web("XY");
    a.calibrate_standard();
    for (x, y) in [(250.0, 175.0), (300.0, 150.0), (350.0, 130.0)] {
        a.tap(x, y);
    }
    a.tap(300.0, 150.0);
    a.key(Key::Delete);
    assert_eq!(a.rows(), 2);
    a.assert_row(0, &[5.0, 5.0]);
    close(a.row(1)[0], 8.333, 0.005);
    // the newest is in hand when nothing was picked
    a.tap(400.0, 100.0);
    a.key(Key::Delete);
    assert_eq!(a.rows(), 2);
    // a point can stand where a calibration point stands
    a.tap(100.0, 250.0);
    assert_eq!(a.rows(), 3);
    assert!(a.text().contains("0.00|0.00") || a.text().contains("0|0"), "{}", a.text());
}

#[test]
fn a_selection_is_counted_and_is_of_one_series() {
    let mut a = four();
    a.press(SELECT);
    a.pull((70.0, 70.0), (420.0, 340.0));
    a.assert_says("4 points selected");
    a.tap(200.0, 200.0);
    a.assert_says("1 point selected");
    a.key(Key::Escape);
    a.assert_says("Click a point");
    a.tool("+ Add");
    a.pick_series(0);
    a.press(SELECT);
    a.pull((170.0, 150.0), (285.0, 230.0));
    a.assert_says("2 points selected");
    a.pick_series(1);
    a.assert_silent("points selected");
    a.key(Key::Delete);
    a.pick_series(0);
    assert_eq!(a.points().len(), 4);
}

#[test]
fn the_ways_to_select_fold_out_and_the_picked_one_stays() {
    let mut a = four();
    let lasso = "Lasso - Drag a freeform loop around points";
    a.press(SELECT);
    assert!(!a.has(lasso));
    a.press(SELECT);
    assert!(a.has(lasso));
    a.tap(600.0, 400.0);
    assert!(!a.has(lasso), "a press elsewhere folds them in");
    a.press(SELECT);
    a.press(lasso);
    let path = [(170.0, 150.0), (285.0, 150.0), (285.0, 235.0), (170.0, 235.0), (170.0, 150.0)];
    a.stroke(&path);
    a.assert_says("2 points selected");
    a.tap(600.0, 400.0);
    a.assert_silent("points selected");
}

#[test]
fn a_ruler_snaps_to_a_point_and_leaves_it() {
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.tap(250.0, 175.0);
    let was = a.points();
    a.press("Measure");
    a.press("Distance");
    a.tap(252.0, 177.0);
    a.tap(400.0, 100.0);
    assert_eq!(a.w().measures.list.len(), 1);
    let p = &a.w().measures.list[0].points;
    let near = |x: f64, y: f64| p.iter().any(|q| (q.x - x).hypot(q.y - y) < 0.01);
    assert!(near(was[0].0, was[0].1), "{p:?} {was:?}");
    a.points_tool();
    assert_eq!(a.points(), was);
    a.press("Measure");
    a.press("Measure");
    assert!(!a.shows("Distance"));
}

#[test]
fn a_scale_gives_lengths_in_its_unit_and_measurements_undo_and_redo() {
    let mut a = App::web("XY");
    a.press("Measure");
    a.press("Set scale");
    a.tap(350.0, 200.0);
    a.tap(450.0, 200.0);
    a.say("100");
    a.press("Distance");
    a.assert_says("1 px");
    a.tap(350.0, 200.0);
    a.tap(450.0, 200.0);
    assert!(a.w().measure_views()[0].value.starts_with("100"), "{}", a.w().measure_views()[0].value);
    a.undo();
    assert!(a.w().measures.list.is_empty());
    a.press("Redo (Ctrl+Y or Ctrl+Shift+Z)");
    assert_eq!(a.w().measures.list.len(), 1);
    a.press("Area");
    a.tap(350.0, 300.0);
    a.tap(400.0, 300.0);
    assert!(a.greyed("Finish"));
    a.tap(400.0, 400.0);
    assert!(!a.greyed("Finish"));
    a.press("Finish");
    assert_eq!(a.w().measures.list.len(), 2);
}

#[test]
fn a_slope_is_read_in_the_axes_units() {
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.press("Measure");
    a.tap(350.0, 250.0);
    a.tap(450.0, 200.0);
    assert!(a.w().measure_views()[0].value.starts_with("slope 1"), "{}", a.w().measure_views()[0].value);
}

fn reads_five(a: &mut App) {
    let r = a.row(0);
    assert!(a.calibrated() && r.iter().all(|v| (v - 5.0).abs() < 0.05), "{r:?}");
}

fn size(a: &App) -> (usize, usize) {
    let i = a.w().image.as_ref().unwrap();
    (i.width, i.height)
}

fn with_five() -> App {
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.tap(250.0, 175.0);
    a
}

#[test]
fn a_turned_and_a_cropped_picture_keep_the_reading_and_come_back_by_undo() {
    let mut a = with_five();
    let was = size(&a);
    a.press("Edit image (crop, rotate, flip, straighten)");
    a.press("Rotate \u{21bb}");
    assert_eq!(size(&a), (was.1, was.0));
    reads_five(&mut a);
    a.undo();
    assert_eq!(size(&a), was);
    reads_five(&mut a);
    a.press("Redo (Ctrl+Y or Ctrl+Shift+Z)");
    assert_eq!(size(&a), (was.1, was.0));
    a.undo();
    a.press("Crop\u{2026}");
    assert!(!a.has("Apply crop"), "nothing is drawn yet");
    a.tap(470.0, 120.0);
    a.assert_silent("Crop to");
    assert!(!a.has("Apply crop"), "a click is no box");
    a.pull((470.0, 120.0), (640.0, 320.0));
    a.assert_says("Crop to");
    a.press("Apply crop");
    assert_ne!(size(&a), was);
    reads_five(&mut a);
    a.assert_says("cropped from");
    a.undo();
    assert_eq!(size(&a), was);
    a.assert_silent("cropped from");
    reads_five(&mut a);
}

#[test]
fn a_mask_leaves_the_picture_the_view_and_the_reading() {
    let mut a = with_five();
    let (was, view) = (a.w().image.clone().unwrap(), a.w().view);
    a.press("Legend: mark it, detect it, or mask an area");
    a.press("Mask an area");
    a.assert_says("Mask an area: drag a box");
    a.pull((420.0, 200.0), (900.0, 600.0));
    assert_eq!(a.w().session.get_not_data_regions().len(), 1);
    assert!(std::sync::Arc::ptr_eq(&was, a.w().image.as_ref().unwrap()));
    assert_eq!(a.w().view, view);
    a.assert_silent("cropped from");
    reads_five(&mut a);
}

#[test]
fn the_tilt_of_the_axes_is_taken_out_of_the_picture() {
    let mut a = App::web("XY");
    a.mark_area((100.0, 100.0), (400.0, 280.0));
    a.tap(100.0, 250.0);
    a.say("0");
    a.tap(400.0, 280.0);
    a.say("10");
    a.say("0");
    a.tap(100.0, 100.0);
    a.say("10");
    a.calibrate();
    a.press("Edit image (crop, rotate, flip, straighten)");
    a.0.get_by_role_and_label(Role::Slider, "Straighten").focus();
    a.0.run_steps(2);
    for _ in 0..30 {
        a.key(Key::ArrowRight);
    }
    a.assert_says("3.0\u{b0}");
    a.press("Auto-straighten");
    let t = a.w().image_editing.angle;
    assert!(t < -3.0 && t > -8.0, "{t}");
    a.press("Apply angle");
    a.until("the turn", |a| a.w().image_editing.angle == 0.0);
    assert!(a.calibrated());
    a.press("Auto-straighten");
    assert!(a.w().image_editing.angle.abs() < 0.051, "{}", a.w().image_editing.angle);
}

#[test]
fn another_type_asks_before_unsaved_work_goes_even_after_a_canceled_export() {
    let mut a = with_five();
    a.0.state_mut().dialogs.answer_with(None);
    a.press("Export");
    a.press("CSV (.csv)");
    a.settle();
    a.pick_type("XY", "Bar");
    a.assert_says("Discard unsaved work?");
    a.press("Cancel");
    assert_eq!((a.w().config_id.as_str(), a.points().len()), ("xy", 1));
    a.pick_type("XY", "Bar");
    a.say_yes();
    assert_eq!(a.w().config_id, "bar");
}

#[test]
fn a_reused_place_brings_its_value() {
    let mut a = App::web("XY");
    a.tick(Role::CheckBox, "Common origin - X1 & Y1 are the same point");
    a.mark_area((100.0, 100.0), (400.0, 250.0));
    a.tap(100.0, 250.0);
    a.say("7");
    a.tap(400.0, 250.0);
    a.say("10");
    let at = a.0.query_all_by_role_and_label(Role::Button, "X1").map(|n| n.rect().center()).max_by(|p, q| p.x.total_cmp(&q.x)).unwrap();
    a.press_at(at, 1);
    let v: Vec<_> = a.0.get_all_by_role(Role::TextInput).filter_map(|n| n.accesskit_node().value()).collect();
    assert!(v.iter().any(|v| v == "7"), "{v:?}");
}

#[test]
fn the_series_color_is_picked_off_the_figure_from_its_own_menu() {
    let mut a = App::web("XY");
    a.calibrate_standard();
    let was = a.w().session.get_dataset_infos()[0].color;
    a.press("Series color");
    a.press("Take this series\u{2019} color from the image");
    a.assert_says("Pipette armed");
    a.click(300.0, 150.0);
    a.assert_silent("Pipette armed");
    assert_ne!(a.w().session.get_dataset_infos()[0].color, was);
    assert_eq!(a.mode(), ToolMode::PlacePoint);
}

#[test]
fn the_undone_crop_is_not_saved() {
    let at = folder("uncropped").join("p.zip");
    let mut a = with_five();
    a.press("Edit image (crop, rotate, flip, straighten)");
    a.press("Crop\u{2026}");
    a.pull((450.0, 90.0), (780.0, 450.0));
    a.press("Apply crop");
    a.undo();
    a.save_to(&at);
    let p = App::saved(&at);
    assert!(p["provenance"]["edits"].as_array().is_none_or(Vec::is_empty), "{}", p["provenance"]);
}
