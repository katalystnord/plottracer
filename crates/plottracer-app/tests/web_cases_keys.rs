//! Today's cases for the keyboard, the mouse buttons, undo, typed values, the zoom menu and what opens a figure.
mod driver;
mod web;
use driver::*;
use egui::accesskit::Role;
use egui::{Event, Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};
use plottracer_engine::tool_mode::ToolMode;
use web::folder;

fn one() -> App {
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.tap(250.0, 175.0);
    a.assert_row(0, &[5.0, 5.0]);
    a
}

fn with(a: &mut App, m: Modifiers, k: Key) {
    a.0.key_press_modifiers(m, k);
    a.0.run_steps(3);
}

const REDO: Modifiers = Modifiers { alt: false, ctrl: true, shift: true, mac_cmd: false, command: true };

#[test]
fn undo_and_redo_go_step_by_step_through_points_calibration_series_and_names() {
    let mut a = App::web("XY");
    assert!(a.greyed("Redo (Ctrl+Y or Ctrl+Shift+Z)"));
    a.calibrate_standard();
    a.tap(250.0, 175.0);
    a.undo();
    assert!(a.points().is_empty());
    a.press("Redo (Ctrl+Y or Ctrl+Shift+Z)");
    a.assert_row(0, &[5.0, 5.0]);
    assert!(a.greyed("Redo (Ctrl+Y or Ctrl+Shift+Z)"));
    a.ctrl(Key::Z);
    assert!(a.points().is_empty() && a.calibrated());
    with(&mut a, REDO, Key::Z);
    a.assert_row(0, &[5.0, 5.0]);
    a.undo();
    a.undo();
    assert!(!a.calibrated());
    let mut a = one();
    let names = |a: &App| a.w().session.get_dataset_infos().into_iter().map(|i| i.name).collect::<Vec<_>>();
    a.press("+ Add");
    assert_eq!(names(&a).len(), 2);
    a.undo();
    assert_eq!(names(&a), ["Series 1"]);
    a.press("Redo (Ctrl+Y or Ctrl+Shift+Z)");
    assert_eq!(names(&a).len(), 2);
    a.undo();
    a.type_in("Series name", "Sample A");
    assert_eq!(names(&a), ["Sample A"]);
    a.undo();
    assert_eq!(names(&a), ["Series 1"], "one name, one step");
    assert_eq!(a.points().len(), 1);
}

#[test]
fn a_typed_value_moves_its_point_wears_brackets_and_loses_them_when_the_point_moves() {
    let mut a = one();
    a.type_cell("Series 1 X", 0, "8");
    let t = a.cells(0);
    assert!(t[0].starts_with('[') && !t[1].contains('['), "{t:?}");
    a.assert_row(0, &[8.0, 5.0]);
    a.assert_says("user edited value");
    a.ctrl(Key::Z);
    a.assert_row(0, &[5.0, 5.0]);
    a.assert_silent("user edited value");
    a.type_cell("Series 1 X", 0, "8");
    a.0.run_steps(30); // past the time in which a press still belongs to the double click
    let at = a.cell_at("Series 1 X", 0);
    a.press_at(at, 1);
    a.key(Key::ArrowRight);
    assert!(!a.text().contains('['));
    a.assert_silent("user edited value");
}

#[test]
fn a_cell_opened_and_left_keeps_its_reading() {
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.tap(251.0, 176.0);
    assert_eq!(a.cells(0), ["5.03", "4.93"]);
    let was = a.points();
    a.open_cell("Series 1 X", 0);
    let seeded = a.0.get_all_by_role(Role::TextInput).filter_map(|n| n.accesskit_node().value()).find(|v| v.starts_with("5.03")).expect("the cell's box");
    close(seeded.parse().unwrap(), 5.0333333, 1e-6);
    a.press_at(egui::pos2(4.0, 4.0), 1);
    assert_eq!((a.points(), a.cells(0)), (was, vec!["5.03".to_string(), "4.93".to_string()]));
    a.assert_silent("user edited value");
}

#[test]
fn shifted_arrows_move_further_and_each_press_is_an_undo() {
    let mut a = one();
    for k in [Key::ArrowRight, Key::ArrowUp] {
        for _ in 0..20 {
            with(&mut a, Modifiers::SHIFT, k);
        }
    }
    let moved = a.points()[0];
    a.ctrl(Key::Z);
    let back = a.points()[0];
    assert!(back.1 > moved.1 && (back.1 - moved.1) < 15.0, "one press: {moved:?} {back:?}");
    assert_eq!(back.0, moved.0);
}

#[test]
fn enter_calibrates_escape_lets_go_and_del_takes_what_is_picked() {
    let mut a = App::web("XY");
    a.mark_area((100.0, 100.0), (400.0, 250.0));
    for (p, v) in [((100.0, 250.0), Some("0")), ((400.0, 250.0), Some("10")), ((100.0, 100.0), None)] {
        if v.is_none() {
            a.say("0");
        }
        a.tap(p.0, p.1);
        a.say(v.unwrap_or("10"));
    }
    assert!(!a.calibrated());
    a.key(Key::Enter);
    assert!(a.calibrated());
    a.points_tool();
    a.tap(250.0, 175.0);
    a.key(Key::Escape);
    a.key(Key::Delete);
    assert_eq!(a.points().len(), 1);
    a.press("Measure");
    let slope = |a: &mut App| {
        a.tap(460.0, 300.0);
        a.tap(660.0, 180.0);
        assert_eq!(a.w().measures.list.len(), 1);
    };
    slope(&mut a);
    a.tap(460.0, 300.0);
    a.key(Key::Delete);
    assert!(a.w().measures.list.is_empty() && a.points().len() == 1);
    slope(&mut a);
    a.right_click((460.0, 300.0));
    a.press("Delete measurement");
    assert!(a.w().measures.list.is_empty());
    // the keys with Ctrl are the menu's, not the tools'
    a.points_tool();
    for k in [Key::Num3, Key::Num1] {
        a.ctrl(k);
    }
    assert_eq!((a.points().len(), a.mode()), (1, ToolMode::PlacePoint));
}

fn space(a: &mut App, down: bool) {
    a.0.event(Event::Key { key: Key::Space, physical_key: None, pressed: down, repeat: false, modifiers: Modifiers::NONE });
    a.0.step();
}

#[test]
fn a_plain_drag_does_nothing_and_space_and_the_middle_button_pan_off_a_point() {
    let mut a = one();
    let at = |a: &App| a.of(0.0, 0.0);
    let was = at(&a);
    a.pull((300.0, 300.0), (380.0, 360.0));
    assert_eq!((at(&a), a.points().len()), (was, 1));
    space(&mut a, true);
    a.pull((250.0, 175.0), (330.0, 235.0));
    space(&mut a, false);
    assert_ne!(at(&a), was);
    a.assert_row(0, &[5.0, 5.0]);
    let now = at(&a);
    a.pan((330.0, 235.0), (300.0, 200.0));
    assert_ne!(at(&a), now);
    a.assert_row(0, &[5.0, 5.0]);
    // in a text field a space is a space
    a.type_in("Series name", "a b");
    assert_eq!(a.w().session.get_dataset_infos()[0].name, "a b");
    // a button that has the keyboard keeps its Space
    a.0.get_by_role_and_label(Role::Button, "Undo (Ctrl+Z)").focus();
    a.0.run_steps(2);
    assert!(a.0.ctx.memory(|m| m.focused().is_some()), "the button has the keyboard");
    let now = at(&a);
    space(&mut a, true);
    assert_eq!(a.w().session.get_dataset_infos()[0].name, "Series 1", "and is pressed by it");
    a.pull((400.0, 300.0), (480.0, 340.0));
    space(&mut a, false);
    assert_eq!(at(&a), now, "the button had the keyboard");
}

#[test]
fn the_empty_canvas_offers_the_views() {
    let mut a = one();
    a.wheel_at((600.0, 400.0), -3.0);
    assert_ne!(a.w().view.scale, 1.0);
    a.right_click((550.0, 230.0));
    assert!(a.has("Fit to view"));
    a.press("Reset zoom (100%)");
    assert_eq!(a.w().view.scale, 1.0);
}

#[test]
fn the_zoom_slider_goes_from_end_to_end_with_the_buttons() {
    let a = App::web_empty();
    assert!(a.0.query_all_by_role(Role::Button).filter(|n| n.accesskit_node().label().is_some_and(|l| l.starts_with("Zoom "))).all(|n| n.accesskit_node().is_disabled()));
    let mut a = App::web("XY");
    a.press("Zoom 100%");
    let v = |a: &App| a.0.get_by_role_and_label(Role::Slider, "Zoom").accesskit_node().numeric_value().unwrap();
    let was = v(&a);
    assert!(was > 0.0 && was < 100.0);
    a.press("Zoom In");
    assert!(v(&a) > was);
    a.0.get_by_role_and_label(Role::Slider, "Zoom").focus();
    a.0.run_steps(2);
    a.key(Key::End);
    assert_eq!(a.w().view.scale, 20.0);
    a.key(Key::Home);
    close(a.w().view.scale, 0.05, 1e-9);
    a.press_at(egui::pos2(20.0, 20.0), 1);
    assert!(!a.has("Zoom Out"));
}

#[test]
fn alt_badges_go_with_the_window_s_focus() {
    let mut a = App::web("XY");
    let alt = |a: &mut App| {
        a.0.event_modifiers(Event::ModifiersChanged(Modifiers::ALT), Modifiers::ALT);
        a.0.step();
        a.0.event(Event::ModifiersChanged(Modifiers::NONE));
        a.0.run_steps(2);
        assert!(plottracer_app::keys::tips_shown(&a.0.ctx));
    };
    alt(&mut a);
    a.0.event(Event::WindowFocused(false));
    a.0.run_steps(2);
    assert!(!plottracer_app::keys::tips_shown(&a.0.ctx));
    a.0.event(Event::WindowFocused(true));
    a.0.run_steps(2);
    a.key(Key::Num0);
    assert_eq!(a.mode(), ToolMode::Pan);
    alt(&mut a);
    a.key(Key::Num2);
    assert_eq!(a.mode(), ToolMode::Calibrate);
    alt(&mut a);
    a.key(Key::Escape);
    assert!(!plottracer_app::keys::tips_shown(&a.0.ctx));
}

#[test]
fn a_categorical_line_is_exported_by_position() {
    let at = folder("line").join("l.csv");
    let mut a = App::web("Line");
    a.mark_area((100.0, 100.0), (500.0, 300.0));
    a.tap(100.0, 250.0);
    a.say("0");
    a.tap(100.0, 100.0);
    a.say("100");
    a.category_ticks((100.0, 300.0), (500.0, 300.0), 4);
    a.calibrate();
    a.points_tool();
    a.tap(350.0, 200.0);
    a.tap(200.0, 150.0);
    a.export("CSV (.csv)", &at);
    let csv = std::fs::read_to_string(at).unwrap();
    let lines: Vec<Vec<&str>> = csv.trim().lines().map(|l| l.split(',').collect()).collect();
    assert_eq!(lines.len(), 3);
    assert!(lines[0].contains(&"Value"));
    let i = lines[0].iter().position(|h| *h == "Position").unwrap();
    let mut p: Vec<&str> = lines[1..].iter().map(|l| l[i]).collect();
    p.sort();
    assert_eq!(p, ["2", "3"]);
}

#[test]
fn nothing_is_calibrated_before_the_figure_is_captured() {
    let mut a = App::web_uncaptured("XY", &repo().join("samples/xy-stress-strain.png"));
    assert!(a.greyed("Calibrate"));
    a.capture();
    assert!(!a.greyed("Calibrate"));
    a.calibrate_only();
}

#[test]
fn the_empty_window_names_what_it_reads_and_a_file_it_does_not_is_refused_by_name() {
    let mut a = App::web_empty();
    a.assert_says("PNG, JPG, GIF, BMP, WEBP, SVG");
    let at = folder("refused").join("notes.bin");
    std::fs::write(&at, [0, 1, 2, 3]).unwrap();
    a.0.state_mut().open_path(&at);
    a.settle();
    a.assert_says("notes.bin");
    a.assert_says("PlotTracer reads");
    a.assert_says("PNG, JPG, GIF, BMP, WEBP, SVG");
}
