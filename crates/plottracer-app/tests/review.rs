//! What the code review of 2026-12-23 found in the window (`docs/code-review-2026-12-23.md`), each by its number there.
mod driver;
mod web;
use driver::*;
use egui::accesskit::Role;
use egui::{Event, Key, Modifiers, PointerButton, Pos2};
use egui_kittest::kittest::Queryable;
use plottracer_app::challenge::Phase;
use web::folder;

const SELECT: &str = "Select - Rectangle: Click a point, or drag a box. Click for more modes; Del removes, arrows nudge.";

fn xy() -> App {
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.points_tool();
    a
}

/// Two lines of three points each, both picked by their headings, the second one active.
fn two_lines_picked() -> (App, impl Fn(&mut App, &str, bool)) {
    let mut a = App::web("Contour");
    a.calibrate_standard();
    a.points_tool();
    for x in [150.0, 200.0, 250.0] {
        a.tap(x, 200.0);
    }
    a.press("+ Add");
    a.points_tool();
    for x in [300.0, 330.0, 360.0] {
        a.tap(x, 150.0);
    }
    let head = |a: &mut App, name: &str, shift: bool| {
        a.0.run_steps(30);
        let at = a.0.query_all_by_role_and_label(Role::ColumnHeader, name).next().unwrap_or_else(|| panic!("no heading {name}")).rect().center();
        press_with(a, at, if shift { Modifiers::SHIFT } else { Modifiers::NONE });
    };
    a.press("Pan");
    head(&mut a, "Series 2", false);
    head(&mut a, "Series 1", true);
    a.assert_says("6 points selected");
    (a, head)
}

fn press_with(a: &mut App, at: Pos2, modifiers: Modifiers) {
    a.0.hover_at(at);
    a.0.step();
    for pressed in [true, false] {
        a.0.event_modifiers(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers }, modifiers);
        a.0.step();
    }
    a.0.event(Event::ModifiersChanged(Modifiers::NONE));
    a.0.run_steps(3);
}

fn points_of(a: &App, series: usize) -> Vec<(f64, f64)> {
    a.w().session.all_series()[series].all_points().iter().map(|p| (p.x, p.y)).collect()
}

fn heatmap(sample: &str) -> App {
    let t = truth(sample);
    let mut a = App::over("Heatmap", sample);
    let k = &t["calibration"]["anchors"];
    a.mark((px(&k["y2"]).0, px(&k["y2"]).1), px(&k["x2"]));
    while let Some(s) = a.w().session.get_current_step() {
        if s.key == "k1" {
            a.drag(px(&k["k1"]), px(&k["k2"]));
            continue;
        }
        let count = |axis: &str| (t["grid"][axis].as_array().unwrap().len() - 1).to_string();
        let values: Vec<String> = s
            .value_fields
            .iter()
            .map(|f| match f.label.as_str() {
                "Columns" => count("x"),
                "Rows" => count("y"),
                _ => k[&s.key]["value"].to_string(),
            })
            .collect();
        a.step(&s.key, px(&k[&s.key]), &values.iter().map(String::as_str).collect::<Vec<_>>());
    }
    a.calibrate();
    a
}

#[test]
fn r2_turning_the_picture_leaves_every_cell_its_value() {
    for turn in ["Flip H", "Flip V"] {
        let mut a = heatmap("heatmap-weld-temperature");
        a.press("Read cells");
        let values = |a: &App| a.w().heatmap.cells.iter().map(|c| c.value.unwrap()).collect::<Vec<_>>();
        let was = values(&a);
        a.press("Edit image (crop, rotate, flip, straighten)");
        a.press(turn);
        for (now, was) in values(&a).into_iter().zip(was) {
            close(now, was, 6.0);
        }
        assert_eq!(a.w().heatmap_axis_moved(), None, "{turn}: the axes went with the picture");
    }
}

#[test]
fn r3_a_map_measures_up_from_the_pictures_foot_after_an_undo_across_types() {
    let mut a = App::web("Area");
    a.mark_area((90.0, 150.0), (420.0, 450.0));
    a.tap(100.0, 300.0);
    a.tap(400.0, 300.0);
    a.say("30");
    a.calibrate();
    a.points_tool();
    a.tap(200.0, 200.0);
    let was = a.row(0);
    a.pick_type("Area", "XY");
    if a.asked() {
        a.say_yes();
    }
    a.undo();
    assert!(a.calibrated());
    // the same length over twice the distance: every value is half of what it was
    a.pull((400.0, 300.0), (700.0, 300.0));
    a.assert_says("Not calibrated");
    a.calibrate();
    let half = a.row(0);
    assert!((half[0] - was[0] / 2.0).abs() < 0.06 && (half[1] - was[1] / 2.0).abs() < 0.06, "{half:?} from {was:?}");
    a.points_tool();
    a.tap(260.0, 200.0);
    let next = a.row(1);
    assert!((next[1] - half[1]).abs() < 0.005, "the same height: {next:?}, {half:?}");
}

#[test]
fn r4_exporting_one_series_of_two_is_not_saving_the_work() {
    let at = folder("review-export").join("one.csv");
    let mut a = xy();
    a.tap(250.0, 175.0);
    a.press("+ Add");
    a.points_tool();
    a.tap(400.0, 120.0);
    a.export("CSV (.csv)", &at);
    assert!(at.exists() && a.w().is_dirty(), "the other series is in no file");
    a.0.state_mut().w.export_all = true;
    a.export("CSV (.csv)", &at);
    assert!(!a.w().is_dirty());
}

#[test]
fn w1_undo_pressed_while_a_name_is_typed_takes_back_the_name() {
    let mut a = xy();
    a.tap(250.0, 175.0);
    let at = a.0.get_by_role_and_label(Role::TextInput, "Series name").rect().center();
    a.press_at(at, 1);
    a.0.key_press_modifiers(Modifiers::COMMAND, Key::A);
    a.0.event(Event::Text("Sample A".into()));
    a.0.run_steps(2);
    a.undo();
    assert_eq!(a.w().session.get_dataset_infos()[0].name, "Series 1");
    assert_eq!(a.w().session.get_data_points().len(), 1, "the point was placed before the name was typed");
}

#[test]
fn w2_a_drag_on_the_figure_takes_the_keyboard_from_a_text_field() {
    let mut a = xy();
    a.tap(250.0, 175.0);
    a.tap(400.0, 120.0);
    let at = a.0.get_by_role_and_label(Role::TextInput, "Series name").rect().center();
    a.press_at(at, 1);
    a.press_at(at, 1);
    a.press(SELECT);
    let at = a.0.get_by_role_and_label(Role::TextInput, "Series name").rect().center();
    a.press_at(at, 1);
    a.pull((220.0, 150.0), (290.0, 210.0));
    a.key(Key::Delete);
    assert_eq!(a.w().session.get_data_points().len(), 1, "Delete is the selection's");
    assert_eq!(a.w().session.get_dataset_infos()[0].name, "Series 1");
}

#[test]
fn w3_escape_that_closes_help_leaves_the_figure_as_it_is() {
    let mut a = xy();
    a.tap(250.0, 175.0);
    a.tap(400.0, 120.0);
    a.press(SELECT);
    a.pull((220.0, 150.0), (290.0, 210.0));
    assert_eq!(a.w().selected.len(), 1);
    a.key(Key::F1);
    assert!(a.has("How to use PlotTracer"));
    a.key(Key::Escape);
    assert!(!a.has("How to use PlotTracer"), "Help closes");
    assert_eq!(a.w().selected.len(), 1);
}

#[test]
fn w5_a_typed_color_is_a_step_even_when_escape_leaves_the_box() {
    let mut a = xy();
    a.tap(250.0, 175.0);
    let at = folder("review-color").join("p.zip");
    a.save_to(&at);
    let was = a.w().session.get_dataset_infos()[0].color;
    a.press("Series color");
    let field = a.0.get_by_role_and_label(Role::TextInput, "Series color, hex").rect().center();
    a.press_at(field, 1);
    a.0.key_press_modifiers(Modifiers::COMMAND, Key::A);
    a.0.event(Event::Text("#ff8800".into()));
    a.0.run_steps(2);
    a.key(Key::Escape);
    a.key(Key::Escape);
    let now = a.w().session.get_dataset_infos()[0].color;
    if now != was {
        assert!(a.w().is_dirty());
        a.undo();
        assert_eq!(a.w().session.get_dataset_infos()[0].color, was);
        assert_eq!(a.w().session.get_data_points().len(), 1);
    }
}

#[test]
fn b1_shift_on_the_active_lines_heading_takes_it_off_the_selection() {
    let (mut a, head) = two_lines_picked();
    let active = a.w().session.get_active_dataset_index();
    head(&mut a, &format!("Series {}", active + 1), true);
    a.assert_says("3 points selected");
    assert!(a.w().selected.is_empty(), "none of them is of the active line");
}

#[test]
fn b2_swapping_which_color_rises_is_one_step() {
    let mut a = App::web("Candlestick");
    a.calibrate_bars(4);
    for y in [370.0, 340.0, 310.0, 280.0] {
        a.tap(300.0, y);
    }
    a.save_to(&folder("review-candle").join("p.zip"));
    a.tick(Role::CheckBox, "Swap which color rises");
    assert!(a.w().session.candles_flipped() && a.w().is_dirty());
    a.undo();
    assert!(!a.w().session.candles_flipped());
    assert_eq!(a.w().session.get_candlestick_glyphs().len(), 1, "the candle stays whole");
}

#[test]
fn b3_the_arrows_move_what_delete_would_take() {
    let (mut a, _) = two_lines_picked();
    let was = [points_of(&a, 0), points_of(&a, 1)];
    a.key(Key::ArrowRight);
    for (i, was) in was.iter().enumerate() {
        for (now, was) in points_of(&a, i).iter().zip(was) {
            assert!(now.0 > was.0 && now.1 == was.1, "series {}", i + 1);
        }
    }
    a.undo();
    assert_eq!([points_of(&a, 0), points_of(&a, 1)], was, "one step");
}

#[test]
fn b4_another_number_of_boundaries_puts_the_picked_cell_down() {
    let mut a = heatmap("heatmap-weld-temperature");
    a.press("Read cells");
    let at = a.0.get_by_label_contains("Cell C2 R1:").rect().center();
    a.press_at(at, 1);
    assert_eq!(a.w().picked_cell(), Some((1, 0)));
    a.0.state_mut().w.add_boundary(true);
    assert_eq!(a.w().heatmap.picked.len(), 0, "C2 may be another patch of the figure now");
    let new = a.w().heatmap.boundary.clone().expect("the new boundary is picked");
    a.0.state_mut().w.remove_boundary();
    assert_ne!(a.w().heatmap.boundary.as_ref(), Some(&new), "its name may be another boundary's now");
}

#[test]
fn b5_a_calibration_value_left_as_it_was_leaves_the_calibration() {
    let mut a = xy();
    a.tap(250.0, 175.0);
    let p = a.w().session.get_placed_points().get("x2").unwrap().values[0].clone();
    a.0.state_mut().w.begin_value_edit("x2", 0, &p);
    a.0.state_mut().w.commit_value_edit();
    a.0.run_steps(3);
    assert!(a.calibrated());
}

#[test]
fn b6_calibrating_a_heatmap_is_one_step() {
    let mut a = heatmap("heatmap-weld-temperature");
    assert!(a.calibrated() && a.w().shown_grid().is_some());
    a.undo();
    assert!(!a.calibrated(), "Calibrate finds the grid too: one press, one step");
}

#[test]
fn b7_cancel_before_the_challenge_leaves_the_figure_open() {
    let mut a = xy();
    a.tap(250.0, 175.0);
    a.save_to(&folder("review-challenge").join("p.zip"));
    a.press("Help (F1)");
    a.press("Take The Trace Challenge");
    assert_eq!(a.w().challenge.phase, Some(Phase::Intro));
    a.press("Cancel");
    assert_eq!(a.w().challenge.phase, None);
    assert_eq!(a.w().session.get_data_points().len(), 1);
}

#[test]
fn e5_a_fit_follows_its_points_and_one_that_cannot_says_why() {
    let mut a = xy();
    for p in [(100.0, 235.0), (130.0, 205.0), (160.0, 175.0)] {
        a.tap(p.0, p.1);
    }
    a.press("Curve Fit");
    a.press("Fit");
    a.assert_says("n = 3");
    a.press("Curve Fit");
    a.points_tool();
    a.tap(190.0, 145.0);
    a.press("Curve Fit");
    a.assert_says("n = 4");
    a.undo();
    assert_eq!(a.w().analysis.fit.as_ref().unwrap().n, 3.0, "the fit goes back with the point");
}

#[test]
fn b8_names_on_offer_go_when_an_undo_takes_their_categories() {
    use plottracer_app::calibration::{LabelTarget, NamesRead};
    use plottracer_engine::ocr_words_to_ticks::TickReading;
    let mut a = App::web("Bar");
    a.calibrate_bars(4);
    a.pull((130.0, 400.0), (170.0, 250.0));
    let names = ["Flax", "Hemp", "Jute", "Sisal"].iter().enumerate().map(|(i, t)| TickReading { category_index: i, text: t.to_string(), confidence: 90.0 }).collect();
    let band = plottracer_engine::image_edit::CropRect { x: 0.0, y: 0.0, width: 10.0, height: 10.0 };
    a.0.state_mut().w.calib.name_offer = Some(NamesRead { target: LabelTarget::Category, band, names, degrees: 0.0, measured: 0.0, slider: 0.0, notice: None });
    a.0.run_steps(3);
    a.undo();
    assert!(a.w().calib.name_offer.is_some(), "the bar went, the categories did not");
    while a.w().calib.name_offer.is_some() {
        assert!(a.w().can_undo(), "nothing withdrew them");
        a.undo();
    }
    assert!(!a.calibrated());
}
