//! The canvas, the Select tool, the Eraser and the keyboard, driven as a user drives them. Pictures go to
//! `target/screenshots`.

use egui::accesskit::Role;
use egui::{vec2, Event, Key, Modifiers, PointerButton, Pos2};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use plottracer_app::app::PlotTracerApp;
use plottracer_app::raster::Raster;
use plottracer_engine::canvas_view::image_to_screen;
use plottracer_engine::tool_mode::ToolMode;
use std::path::PathBuf;

type H = Harness<'static, PlotTracerApp>;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn shot(h: &mut H, name: &str) {
    let out = repo().join("rust/target/screenshots");
    std::fs::create_dir_all(&out).unwrap();
    h.render().unwrap().save(out.join(format!("canvas-{name}.png"))).unwrap();
}

fn at(h: &H, x: f64, y: f64) -> Pos2 {
    let (sx, sy) = image_to_screen(h.state().w.view, x, y);
    h.state().canvas_origin() + vec2(sx as f32, sy as f32)
}

fn button(h: &mut H, pos: Pos2, button: PointerButton, pressed: bool, modifiers: Modifiers) {
    h.event_modifiers(Event::PointerButton { pos, button, pressed, modifiers }, modifiers);
    h.step();
}

fn go(h: &mut H, pos: Pos2) {
    h.event(Event::PointerMoved(pos));
    h.step();
}

fn click_with(h: &mut H, x: f64, y: f64, b: PointerButton, m: Modifiers) {
    let p = at(h, x, y);
    go(h, p);
    button(h, p, b, true, m);
    button(h, p, b, false, m);
    h.run_steps(2);
}

fn click(h: &mut H, x: f64, y: f64) {
    click_with(h, x, y, PointerButton::Primary, Modifiers::NONE);
}

/// Press at the first place, go through the others, and stay down.
fn hold(h: &mut H, path: &[(f64, f64)]) {
    let from = at(h, path[0].0, path[0].1);
    go(h, from);
    button(h, from, PointerButton::Primary, true, Modifiers::NONE);
    for &(x, y) in &path[1..] {
        let p = at(h, x, y);
        go(h, p);
    }
}

fn drag(h: &mut H, path: &[(f64, f64)]) {
    hold(h, path);
    let &(x, y) = path.last().unwrap();
    let p = at(h, x, y);
    button(h, p, PointerButton::Primary, false, Modifiers::NONE);
    h.run_steps(2);
}

fn press(h: &mut H, name: &str) {
    h.get_by_role_and_label(Role::Button, name).click();
    h.run_steps(3);
}

fn value(h: &mut H, v: &str) {
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.event(Event::Text(v.into()));
    h.step();
    h.key_press(Key::Enter);
    h.run_steps(3);
}

fn key(h: &mut H, k: Key) {
    h.key_press(k);
    h.run_steps(3);
}

/// A figure of 800 by 600 with a frame from (100, 500) to (700, 100), calibrated 0 to 10 and 0 to 100.
fn calibrated() -> H {
    let mut h = Harness::builder().with_size(vec2(1440.0, 940.0)).build_eframe(|cc| PlotTracerApp::new(cc));
    h.run_steps(2);
    let (w, hh) = (800usize, 600usize);
    let mut rgba = vec![255u8; w * hh * 4];
    let mut ink = |x: usize, y: usize, c: [u8; 3]| rgba[(y * w + x) * 4..][..3].copy_from_slice(&c);
    for x in 100..=700 {
        for y in [100, 101, 499, 500] {
            ink(x, y, [40, 40, 40]);
        }
        let y = 450.0 - 300.0 * ((x - 100) as f64 / 600.0).powi(2);
        for d in 0..3 {
            ink(x, y as usize + d, [31, 119, 180]);
        }
    }
    for y in 100..=500 {
        for x in [100, 101, 699, 700] {
            ink(x, y, [40, 40, 40]);
        }
    }
    h.state_mut().w.request_open_image(Raster { rgba, width: w, height: hh }, "curve.png".into());
    h.run_steps(4);
    press(&mut h, "Capture figure");
    press(&mut h, "OK");
    skip_data_area(&mut h);
    click(&mut h, 100.0, 500.0);
    value(&mut h, "0");
    click(&mut h, 700.0, 500.0);
    value(&mut h, "10");
    value(&mut h, "0");
    click(&mut h, 100.0, 100.0);
    value(&mut h, "100");
    shot(&mut h, "00-before-calibrate");
    key(&mut h, Key::Enter);
    assert!(h.state().w.session.is_calibrated(), "{:?}", h.state().w.session.get_calibration_error());
    h
}

/// The walk's first step is the data area: drag it round the frame.
fn skip_data_area(h: &mut H) {
    if h.state().w.data_area_step() {
        drag(h, &[(100.0, 100.0), (400.0, 300.0), (700.0, 500.0)]);
        assert!(h.state().w.session.get_data_area().is_some());
    }
}

fn with_points(points: &[(f64, f64)]) -> H {
    let mut h = calibrated();
    press(&mut h, "Data extraction");
    press(&mut h, "Place points");
    for &(x, y) in points {
        click(&mut h, x, y);
    }
    assert_eq!(h.state().w.session.get_data_points().len(), points.len());
    h
}

const FOUR: [(f64, f64); 4] = [(250.0, 430.0), (400.0, 375.0), (520.0, 303.0), (640.0, 207.0)];

fn pixels(h: &H) -> Vec<(f64, f64)> {
    h.state().w.session.get_data_points().iter().map(|p| (p.px, p.py)).collect()
}

fn near(a: (f64, f64), b: (f64, f64)) -> bool {
    (a.0 - b.0).abs() < 0.6 && (a.1 - b.1).abs() < 0.6
}

#[test]
fn a_box_in_select_takes_the_points_inside_it_and_del_removes_them() {
    let mut h = with_points(&FOUR);
    key(&mut h, Key::Num5);
    assert_eq!(h.state().w.mode, ToolMode::Select);
    hold(&mut h, &[(360.0, 260.0), (450.0, 330.0), (560.0, 420.0)]);
    shot(&mut h, "01-select-box");
    drag(&mut h, &[(360.0, 260.0), (450.0, 330.0), (560.0, 420.0)]);
    assert_eq!(h.state().w.selected, vec![1, 2]);
    shot(&mut h, "02-selected");
    key(&mut h, Key::Delete);
    assert_eq!(pixels(&h).len(), 2);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(3);
    assert_eq!(pixels(&h).len(), 4, "one undo brings both back");
}

#[test]
fn the_picker_folds_out_on_the_second_press_and_the_lasso_takes_what_it_encloses() {
    let mut h = with_points(&FOUR);
    let rail = "Select - Rectangle: Click a point, or drag a box. Click for more modes; Del removes, arrows nudge.";
    press(&mut h, rail);
    assert!(!h.state().w.canvas.select_open);
    press(&mut h, rail);
    shot(&mut h, "03-picker");
    press(&mut h, "Lasso - Drag a freeform loop around points");
    assert!(!h.state().w.canvas.select_open);
    let path = [(220.0, 390.0), (420.0, 330.0), (430.0, 420.0), (320.0, 400.0), (240.0, 460.0)];
    hold(&mut h, &path);
    shot(&mut h, "04-lasso");
    let p = at(&h, 240.0, 460.0);
    button(&mut h, p, PointerButton::Primary, false, Modifiers::NONE);
    h.run_steps(2);
    assert_eq!(h.state().w.selected, vec![0, 1]);
}

#[test]
fn shift_adds_to_the_selection_and_the_arrows_move_all_of_it_in_one_undo_step() {
    let mut h = with_points(&FOUR);
    key(&mut h, Key::Num5);
    click(&mut h, FOUR[0].0, FOUR[0].1);
    click_with(&mut h, FOUR[2].0, FOUR[2].1, PointerButton::Primary, Modifiers::SHIFT);
    assert_eq!(h.state().w.selected, vec![0, 2]);
    let before = pixels(&h);
    for _ in 0..3 {
        h.key_down(Key::ArrowRight);
        h.step();
    }
    h.key_up(Key::ArrowRight);
    h.run_steps(2);
    let after = pixels(&h);
    assert!(after[0].0 > before[0].0 && after[2].0 > before[2].0 && after[1] == before[1]);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(3);
    assert_eq!(pixels(&h), before);
}

#[test]
fn the_eraser_takes_the_clicked_point_and_every_point_in_its_box() {
    let mut h = with_points(&FOUR);
    press(&mut h, "Erase - click a point, or drag a box over wrong bits to remove them from every line");
    click(&mut h, FOUR[1].0, FOUR[1].1);
    assert_eq!(pixels(&h).len(), 3);
    drag(&mut h, &[(480.0, 160.0), (560.0, 250.0), (690.0, 340.0)]);
    let left: Vec<_> = h.state().w.session.get_dataset_infos().iter().map(|d| d.point_count).collect();
    assert_eq!(left.iter().sum::<usize>(), 1, "{left:?}");
}

#[test]
fn a_dragged_point_shows_where_it_is_and_is_recorded_where_it_is_dropped() {
    let mut h = with_points(&FOUR);
    hold(&mut h, &[FOUR[1], (410.0, 350.0), (430.0, 300.0)]);
    let live = h.state().w.canvas.drag.clone().expect("a drag is under way");
    assert!(near(live.at, (430.0, 300.0)), "{live:?}");
    assert!(near(pixels(&h)[1], FOUR[1]), "not recorded before it is dropped");
    shot(&mut h, "05-dragging-a-point");
    let p = at(&h, 430.0, 300.0);
    button(&mut h, p, PointerButton::Primary, false, Modifiers::NONE);
    h.run_steps(2);
    assert!(near(pixels(&h)[1], (430.0, 300.0)));
}

#[test]
fn the_middle_button_ctrl_and_space_pan_from_any_tool() {
    let mut h = with_points(&FOUR);
    let start = at(&h, FOUR[0].0, FOUR[0].1);
    for (b, m, space) in [(PointerButton::Middle, Modifiers::NONE, false), (PointerButton::Primary, Modifiers::CTRL, false), (PointerButton::Primary, Modifiers::NONE, true)] {
        let v = h.state().w.view;
        if space {
            h.key_down(Key::Space);
            h.step();
        }
        go(&mut h, start);
        button(&mut h, start, b, true, m);
        go(&mut h, start + vec2(30.0, 20.0));
        button(&mut h, start + vec2(30.0, 20.0), b, false, m);
        if space {
            h.key_up(Key::Space);
            h.step();
        }
        let now = h.state().w.view;
        assert!((now.offset_x - v.offset_x - 30.0).abs() < 0.01 && (now.offset_y - v.offset_y - 20.0).abs() < 0.01, "{b:?}");
        assert_eq!(pixels(&h).len(), 4);
    }
    // the right button never drags, and its menu can fit the view again
    click_with(&mut h, 300.0, 200.0, PointerButton::Secondary, Modifiers::NONE);
    shot(&mut h, "06-canvas-menu");
    press(&mut h, "Fit to view");
    assert!(h.state().w.canvas.menu.is_none());
}

#[test]
fn right_click_on_a_point_offers_what_can_be_done_with_it() {
    let mut h = with_points(&FOUR);
    click_with(&mut h, FOUR[2].0, FOUR[2].1, PointerButton::Secondary, Modifiers::NONE);
    shot(&mut h, "07-point-menu");
    h.get_by_role_and_label(Role::Button, "Set as active");
    h.get_by_role_and_label(Role::Button, "Edit value\u{2026}");
    assert!(h.query_by_role_and_label(Role::Button, "Fit to view").is_none());
    press(&mut h, "Delete point");
    assert_eq!(pixels(&h).len(), 3);
    // a press outside closes it and does nothing else
    click_with(&mut h, FOUR[0].0, FOUR[0].1, PointerButton::Secondary, Modifiers::NONE);
    click(&mut h, 600.0, 450.0);
    assert!(h.state().w.canvas.menu.is_none());
    assert_eq!(pixels(&h).len(), 3);
}

#[test]
fn hidden_marks_leave_a_figure_that_only_pans() {
    let mut h = with_points(&FOUR);
    key(&mut h, Key::H);
    let v = h.state().w.view;
    drag(&mut h, &[(400.0, 375.0), (430.0, 390.0)]);
    assert_ne!(h.state().w.view, v);
    click(&mut h, 300.0, 300.0);
    key(&mut h, Key::Delete);
    assert_eq!(pixels(&h).len(), 4);
    shot(&mut h, "08-marks-hidden");
    key(&mut h, Key::H);
    assert!(!h.state().w.marks_hidden);
}

#[test]
fn alt_shows_every_key_on_its_control_until_something_else_is_pressed() {
    let mut h = with_points(&FOUR);
    h.event_modifiers(Event::ModifiersChanged(Modifiers::ALT), Modifiers::ALT);
    h.step();
    h.event(Event::ModifiersChanged(Modifiers::NONE));
    h.run_steps(2);
    shot(&mut h, "09-key-tips");
    assert!(plottracer_app::keys::tips_shown(&h.ctx));
    key(&mut h, Key::Num7);
    assert!(!plottracer_app::keys::tips_shown(&h.ctx));
    assert_eq!(h.state().w.mode, ToolMode::Measure);
}

#[test]
fn the_zoom_menu_stays_open_while_it_is_used() {
    let mut h = with_points(&FOUR[..1]);
    let name = format!("Zoom {}%", (h.state().w.view.scale * 100.0).round());
    let v = h.state().w.view.scale;
    press(&mut h, &name);
    press(&mut h, "Zoom In");
    shot(&mut h, "10-zoom-menu");
    press(&mut h, "Zoom In");
    assert!((h.state().w.view.scale / v - 1.5625).abs() < 0.01, "{} from {v}", h.state().w.view.scale);
    press(&mut h, "Actual Size");
    assert_eq!(h.state().w.view.scale, 1.0);
    key(&mut h, Key::Escape);
    assert!(h.query_by_role_and_label(Role::Button, "Zoom In").is_none());
    h.key_press_modifiers(Modifiers::COMMAND, Key::Num0);
    h.run_steps(2);
    assert!((h.state().w.view.scale - v).abs() < 1e-9);
}

#[test]
fn a_bar_is_dragged_corner_to_corner() {
    let mut h = calibrated();
    h.state_mut().w.change_type("histogram");
    h.run_steps(3);
    assert!(h.state().w.session.is_calibrated());
    press(&mut h, "Data extraction");
    h.state_mut().w.set_mode(ToolMode::PlacePoint);
    h.run_steps(2);
    let boxed = h.state().w.session.get_config().captures_as_box == Some(true);
    let path = [(200.0, 490.0), (230.0, 400.0), (260.0, 300.0)];
    if boxed {
        hold(&mut h, &path);
        shot(&mut h, "11-bar-box");
        drag(&mut h, &path);
    } else {
        click(&mut h, 200.0, 300.0);
        click(&mut h, 260.0, 300.0);
    }
    assert_eq!(pixels(&h).len(), 2);
    shot(&mut h, "12-bin");
}

#[test]
fn thousands_of_points_stay_smooth() {
    let mut h = calibrated();
    let s = &mut h.state_mut().w.session;
    for i in 0..5000 {
        let t = i as f64 / 5000.0;
        s.add_data_point(100.0 + 600.0 * t, 300.0 + 150.0 * (t * 400.0).sin()).unwrap();
    }
    h.state_mut().w.set_mode(ToolMode::Select);
    h.run_steps(3);
    let from = at(&h, 200.0, 200.0);
    let t = std::time::Instant::now();
    for i in 0..60 {
        go(&mut h, from + vec2(i as f32, i as f32 * 0.5));
    }
    let each = t.elapsed().as_secs_f64() * 1000.0 / 60.0;
    println!("5000 points: {each:.1} ms a frame");
    // a debug build is many times slower: this only holds off a rebuild of the engine's marks at every frame
    assert!(each < if cfg!(debug_assertions) { 120.0 } else { 12.0 }, "{each:.1} ms");
    shot(&mut h, "13-many-points");
}
