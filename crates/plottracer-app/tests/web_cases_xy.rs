//! Today's cases for the XY axes and the tools' modes.
mod driver;
mod web;
use driver::*;
use egui_kittest::kittest::Queryable;
use egui::accesskit::Role;
use egui::Key;
use plottracer_engine::tool_mode::ToolMode;

#[test]
fn four_points_calibrate_and_a_click_reads_exactly() {
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.tap(250.0, 175.0);
    a.assert_row(0, &[5.0, 5.0]);
    // moved, never doubled
    a.pull((250.0, 175.0), (400.0, 100.0));
    a.assert_row(0, &[10.0, 10.0]);
    assert_eq!(a.rows(), 1);
}

#[test]
fn a_value_typed_in_degrees_minutes_and_seconds_is_its_decimal_degrees() {
    let mut a = App::web("XY");
    a.mark_area((100.0, 100.0), (400.0, 250.0));
    a.tap(100.0, 250.0);
    a.say("12\u{b0}30'W");
    a.tap(400.0, 250.0);
    a.say("10 deg 30'");
    a.tap(100.0, 250.0);
    a.say("0");
    a.tap(100.0, 100.0);
    a.say("10");
    a.calibrate();
    a.points_tool();
    a.tap(250.0, 175.0);
    a.assert_row(0, &[-1.0, 5.0]);
}

#[test]
fn a_pacific_map_from_170_e_to_170_w_is_not_read_through_zero() {
    let mut a = App::web("XY");
    a.mark_area((100.0, 100.0), (400.0, 250.0));
    a.tap(100.0, 250.0);
    a.say("170\u{b0}E");
    a.tap(400.0, 250.0);
    a.say("170\u{b0}W");
    a.assert_says("West is to the right of east here, so the map goes over the 180th meridian. Type 190 for 170\u{b0} W.");
    a.say("190");
    a.tap(100.0, 250.0);
    a.say("0");
    a.tap(100.0, 100.0);
    a.say("10");
    a.calibrate();
    a.points_tool();
    a.tap(250.0, 175.0);
    a.assert_row(0, &[180.0, 5.0]);
}

#[test]
fn a_click_on_a_placed_handle_is_the_next_step_s_click() {
    let mut a = App::web("XY");
    a.mark_area((100.0, 100.0), (400.0, 250.0));
    a.tap(100.0, 250.0);
    a.say("0");
    a.tap(400.0, 250.0);
    a.say("10");
    a.tap(100.0, 250.0);
    a.say("0");
    a.tap(100.0, 100.0);
    a.say("10");
    a.calibrate();
}

#[test]
fn a_placed_pixel_is_offered_for_the_step_that_shares_it() {
    let mut a = App::web("XY");
    a.tick(Role::CheckBox, "Common origin - X1 & Y1 are the same point");
    a.mark_area((100.0, 100.0), (400.0, 250.0));
    a.tap(100.0, 250.0);
    a.say("0");
    a.tap(400.0, 250.0);
    a.say("10");
    a.assert_says("Reuse a placed pixel:");
    let reuse = a.label_at("Reuse a placed pixel:");
    let x1 = a.0.query_all_by_label("X1").map(|n| n.rect().center()).find(|p| (p.y - reuse.y).abs() < 8.0).unwrap();
    a.press_at(x1, 1);
    a.say("0");
    a.tap(100.0, 100.0);
    a.say("10");
    a.calibrate();
    a.points_tool();
    a.tap(250.0, 175.0);
    a.assert_row(0, &[5.0, 5.0]);
}

#[test]
fn a_moved_handle_loses_the_calibration_and_the_table_waits_greyed() {
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.tap(250.0, 175.0);
    a.press("Calibrate");
    a.pull((100.0, 100.0), (100.0, 0.0));
    a.assert_says("Not calibrated");
    assert!(a.w().session.shows_last_calibration());
    a.assert_row(0, &[5.0, 5.0]);
    a.open_cell("Series 1 Y", 0);
    assert!(a.0.state().sidebar_state.editing.is_none(), "a grayed value is not typed over");
    a.calibrate();
    assert!(!a.w().session.shows_last_calibration());
    a.assert_row(0, &[5.0, 3.0]);
    assert!(!a.shows("X1"), "Calibrate folds the card again");
    a.press("Calibrate");
    assert!(a.shows("X1"), "the rail's tool opens it");
    a.assert_says("Calibrated \u{2713}");
}

#[test]
fn a_nudge_of_a_handle_loses_the_calibration_too() {
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.tap(250.0, 175.0);
    a.press("Calibrate");
    a.assert_says("click one, then");
    a.tap(400.0, 250.0);
    a.assert_says("Handle selected");
    a.key(Key::ArrowLeft);
    a.assert_says("Not calibrated");
    a.calibrate();
    let r = a.row(0);
    assert!(r[0] > 5.0 && (r[1] - 5.0).abs() < 1e-5, "{r:?}");
}

#[test]
fn any_step_can_be_placed_first_by_its_chip() {
    let mut a = App::web("XY");
    a.press("X2");
    a.assert_says("X2");
    a.tap(400.0, 250.0);
    a.say("10");
    a.tap(100.0, 250.0);
    a.say("0");
    a.say("0");
    a.tap(100.0, 100.0);
    a.say("10");
    a.calibrate();
    a.points_tool();
    a.tap(250.0, 175.0);
    a.assert_row(0, &[5.0, 5.0]);
}

#[test]
fn the_arrows_move_a_point_only_where_points_are_edited() {
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.tap(250.0, 175.0);
    a.press("Measure");
    for _ in 0..10 {
        a.key(Key::ArrowUp);
    }
    a.assert_row(0, &[5.0, 5.0]);
    a.press("Pan");
    let before = a.w().view.offset_x;
    let (w, h) = a.w().canvas_size;
    a.pull((w as f32 - 40.0, h as f32 - 100.0), (w as f32 - 80.0, h as f32 - 60.0));
    assert!((a.w().view.offset_x - before + 40.0).abs() < 0.01, "the figure pans after marks were pressed");
}

#[test]
fn calibrate_picks_no_tool_and_the_card_opens_with_none_picked() {
    let mut a = App::web("XY");
    assert!(a.greyed("Data extraction"));
    a.calibrate_only();
    assert!(!a.greyed("Data extraction"));
    assert_eq!(a.mode(), ToolMode::Pan);
    a.tap(250.0, 175.0);
    assert_eq!(a.rows(), 0);
    a.press("Data extraction");
    for t in ["Find lines", "Color trace", "Fill a region", "Follow guide points", "Place points", "Split a line"] {
        assert!(a.shows(t) && !a.greyed(t), "{t}");
    }
    assert_eq!(a.mode(), ToolMode::Extract);
    a.assert_says("ick a tool in the card");
    a.tap(250.0, 175.0);
    assert_eq!(a.rows(), 0);
    a.press("Place points");
    a.tap(250.0, 175.0);
    a.assert_row(0, &[5.0, 5.0]);
    a.press("Data extraction");
    assert!(!a.shows("Place points"));
    assert_eq!(a.mode(), ToolMode::Pan);
}

#[test]
fn pan_makes_clicks_inert_and_a_drag_on_a_handle_a_pan() {
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.press("Pan");
    a.tap(250.0, 175.0);
    assert_eq!(a.rows(), 0);
    let before = a.w().view.offset_y;
    a.pull((100.0, 100.0), (100.0, 0.0));
    assert!((a.w().view.offset_y - before + 100.0).abs() < 0.01);
}

#[test]
fn a_click_in_calibrate_after_calibration_adds_nothing() {
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.press("Calibrate");
    a.tap(250.0, 175.0);
    assert_eq!(a.rows(), 0);
    a.pull((100.0, 100.0), (100.0, 0.0));
    assert!(!a.calibrated());
    a.calibrate();
    a.points_tool();
    a.tap(250.0, 175.0);
    a.assert_row(0, &[5.0, 3.0]);
}

#[test]
fn a_point_goes_into_curve_order_and_nearest_sorts_a_scattered_one() {
    let mut a = App::web("XY");
    a.calibrate_standard();
    for x in [160.0, 340.0, 250.0] {
        a.tap(x, 200.0);
    }
    for (i, x) in [2.0, 5.0, 8.0].into_iter().enumerate() {
        a.assert_row(i, &[x, 3.333]);
    }
    a.pull((250.0, 200.0), (400.0, 200.0));
    a.assert_row(1, &[10.0, 3.333]);
    a.press("Sort \u{219d} nearest");
    for (i, x) in [2.0, 8.0, 10.0].into_iter().enumerate() {
        a.assert_row(i, &[x, 3.333]);
    }
    a.undo();
    a.assert_row(1, &[10.0, 3.333]);
}

#[test]
fn numbers_pick_tools_but_not_while_a_value_is_typed() {
    let mut a = App::web("XY");
    a.mark_area((100.0, 100.0), (400.0, 250.0));
    a.tap(100.0, 250.0);
    a.say("0");
    a.tap(400.0, 250.0);
    a.0.event(egui::Event::Text("1".into()));
    a.0.key_press(Key::Num0);
    a.0.event(egui::Event::Text("0".into()));
    a.0.run_steps(2);
    assert_eq!(a.mode(), ToolMode::Calibrate, "typed, not pressed");
    a.key(Key::Enter);
    a.tap(100.0, 250.0);
    a.say("0");
    a.tap(100.0, 100.0);
    a.say("10");
    a.calibrate();
    for (k, m) in [(Key::Num0, ToolMode::Pan), (Key::Num2, ToolMode::Calibrate), (Key::Num3, ToolMode::Legend), (Key::Num4, ToolMode::Extract), (Key::Num5, ToolMode::Select)] {
        a.key(k);
        assert_eq!(a.mode(), m);
    }
}
