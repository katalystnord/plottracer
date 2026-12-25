//! The canvas, the Select tool, the Eraser and the keyboard, driven as a user drives them. Pictures go to
//! `target/screenshots`.

mod driver;

use driver::{px, truth, App};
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
    // to look at: a graphics card in software can take too long over it
    if let Ok(picture) = h.render() {
        picture.save(out.join(format!("canvas-{name}.png"))).unwrap();
    }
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
    let mut h = Harness::builder().with_size(vec2(1440.0, 940.0)).wgpu_setup(driver::gpu()).build_eframe(|cc| PlotTracerApp::new(cc));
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
    driver::say_yes(&mut h);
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
    h.key_press_modifiers(Modifiers::COMMAND, Key::Equals);
    h.run_steps(2);
    assert!(h.state().w.view.scale > v * 1.2);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Num0);
    h.run_steps(2);
    assert!((h.state().w.view.scale - v).abs() < 1e-9);
}

#[test]
fn two_clicks_make_a_bin_and_its_mark() {
    let mut h = calibrated();
    h.state_mut().w.change_type("histogram");
    h.run_steps(3);
    press(&mut h, "Data extraction");
    press(&mut h, "Place points");
    click(&mut h, 200.0, 300.0);
    click(&mut h, 260.0, 300.0);
    assert_eq!(h.state().w.session.get_tuple_glyphs().len(), 1);
    shot(&mut h, "12-bin");
    // a type whose points are no line: the box picks from the active series
    key(&mut h, Key::Num5);
    drag(&mut h, &[(240.0, 280.0), (260.0, 300.0), (280.0, 320.0)]);
    assert_eq!(h.state().w.selected, vec![1]);
    key(&mut h, Key::Delete);
    assert!(pixels(&h).len() < 2, "{:?}", pixels(&h));
}

/// Milliseconds a frame: laying out and drawing the whole window, table and magnifier included, and turning it into
/// triangles. What the graphics card then does with them is not in it.
fn frame_ms(h: &mut H, n: usize, mut act: impl FnMut(&mut H, usize)) -> (f64, f64) {
    let (mut drawn, mut cut) = (0.0, 0.0);
    for i in 0..n {
        let t = std::time::Instant::now();
        act(h, i);
        drawn += t.elapsed().as_secs_f64();
        let shapes = h.output().shapes.clone();
        let t = std::time::Instant::now();
        std::hint::black_box(h.ctx.tessellate(shapes, 1.0));
        cut += t.elapsed().as_secs_f64();
    }
    (drawn * 1000.0 / n as f64, cut * 1000.0 / n as f64)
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
    shot(&mut h, "13-many-points");
    let from = at(&h, 200.0, 200.0);
    let hover = frame_ms(&mut h, 60, |h, i| go(h, from + vec2(i as f32, i as f32 * 0.5)));
    let first = pixels(&h)[4999];
    let p = at(&h, first.0, first.1);
    go(&mut h, p);
    button(&mut h, p, PointerButton::Primary, true, Modifiers::NONE);
    let drag = frame_ms(&mut h, 60, |h, i| go(h, p + vec2(5.0 + i as f32, -(i as f32))));
    assert!(h.state().w.canvas.drag.is_some(), "a point is held");
    let change = frame_ms(&mut h, 1, |h, _| button(h, p + vec2(64.0, -59.0), PointerButton::Primary, false, Modifiers::NONE));
    for (what, (drawn, cut)) in [("moving over the figure", hover), ("dragging a point", drag), ("dropping it", change)] {
        println!("5000 points, {what}: {drawn:.1} ms to draw + {cut:.1} ms to triangles");
    }
    // a debug build is many times slower: this only holds off a rebuild of the engine's marks at every frame
    assert!(hover.0 < if cfg!(debug_assertions) { 120.0 } else { 12.0 }, "{hover:?}");
}

/// A bundled bar figure, calibrated by its prompts and its categories marked, ready to place bars.
fn bars(kind: &str, sample: &str) -> App {
    let t = truth(sample);
    let mut a = App::over(kind, sample);
    let anchors = &t["calibration"]["anchors"];
    let (p1, p2, c2) = (px(&anchors["p1"]), px(&anchors["p2"]), px(&anchors["c2"]));
    a.mark((p2.0, p2.1), (c2.0.max(885.0), p1.1));
    a.walk_anchors(&t);
    a.calibrate();
    a.press("Mark categories");
    a.press("Data extraction");
    a.press("Place points");
    a
}

#[test]
fn a_bar_is_one_drag_and_a_corner_of_it_can_be_moved() {
    let mut a = bars("Bar", "bar-tensile-strength");
    assert_eq!(a.w().session.get_config().captures_as_box, Some(true));
    hold(&mut a.0, &[(300.0, 500.0), (320.0, 400.0), (350.0, 300.0)]);
    a.shot("canvas-14-bar-box");
    let end = at(&a.0, 350.0, 300.0);
    button(&mut a.0, end, PointerButton::Primary, false, Modifiers::NONE);
    a.0.run_steps(2);
    assert_eq!(pixels(&a.0).len(), 2);
    a.shot("canvas-15-bar-placed");
    hold(&mut a.0, &[(350.0, 300.0), (360.0, 260.0), (370.0, 220.0)]);
    a.shot("canvas-16-bar-corner-dragged");
    let end = at(&a.0, 370.0, 220.0);
    button(&mut a.0, end, PointerButton::Primary, false, Modifiers::NONE);
    a.0.run_steps(2);
    assert!(near(pixels(&a.0)[1], (370.0, 220.0)), "{:?}", pixels(&a.0));
    a.0.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    a.0.run_steps(3);
    assert!(near(pixels(&a.0)[1], (350.0, 300.0)));
}

#[test]
fn an_error_bar_is_linked_by_a_drag_and_its_cap_stays_on_its_line() {
    let mut h = with_points(&FOUR);
    key(&mut h, Key::Num6);
    assert_eq!(h.state().w.mode, ToolMode::ErrorBars);
    h.state_mut().w.error_bars.base_name = "SD".into();
    hold(&mut h, &[FOUR[1], (402.0, 340.0), (404.0, 320.0)]);
    shot(&mut h, "17-linking-a-cap");
    let end = at(&h, 404.0, 320.0);
    button(&mut h, end, PointerButton::Primary, false, Modifiers::NONE);
    h.run_steps(3);
    assert_eq!(h.state().w.session.get_error_columns(0).len(), 2, "{:?}", h.state().w.error_bars.notice);
    assert!(near(pixels(&h)[1], FOUR[1]), "the point itself has not moved");
    shot(&mut h, "18-whisker");
    key(&mut h, Key::Num5);
    let c = pixels(&h).iter().rposition(|p| (p.1 - 320.0).abs() < 1.0).expect("the cap is a point of its own");
    let cap = pixels(&h)[c];
    hold(&mut h, &[cap, (cap.0 + 40.0, cap.1 - 20.0), (cap.0 + 80.0, cap.1 - 40.0)]);
    let live = h.state().w.canvas.drag.clone().unwrap().at;
    assert!((live.0 - cap.0).abs() < 0.01, "it is on its line while it is held: {live:?}");
    shot(&mut h, "19-cap-dragged");
    let end = at(&h, cap.0 + 80.0, cap.1 - 40.0);
    button(&mut h, end, PointerButton::Primary, false, Modifiers::NONE);
    h.run_steps(3);
    let now = pixels(&h)[c];
    assert!((now.0 - cap.0).abs() < 0.6 && (now.1 - cap.1 + 40.0).abs() < 0.6, "{cap:?} to {now:?}");
}

#[test]
fn the_data_area_is_reshaped_by_a_corner_and_follows_it() {
    let mut h = with_points(&FOUR[..2]);
    key(&mut h, Key::Num2);
    // clear of the axis handle that shares the corner: the one corner no axis step was placed on
    hold(&mut h, &[(700.0, 100.0), (720.0, 80.0), (740.0, 60.0)]);
    shot(&mut h, "20-area-corner");
    let end = at(&h, 740.0, 60.0);
    button(&mut h, end, PointerButton::Primary, false, Modifiers::NONE);
    h.run_steps(3);
    let r = h.state().w.session.get_data_area().unwrap();
    assert!((r.x + r.width - 740.0).abs() < 1.0 && (r.y - 60.0).abs() < 1.0 && (r.y + r.height - 500.0).abs() < 1.0, "{r:?}");
}

#[test]
fn edit_value_opens_the_points_number_in_the_table() {
    let mut h = with_points(&FOUR);
    click_with(&mut h, FOUR[2].0, FOUR[2].1, PointerButton::Secondary, Modifiers::NONE);
    press(&mut h, "Edit value\u{2026}");
    shot(&mut h, "21-edit-value");
    value(&mut h, "8");
    let x = pixels(&h)[2].0;
    assert!((x - 580.0).abs() < 1.0, "8 on the X axis is pixel 580: {x}");
}

#[test]
fn whole_series_takes_the_line_that_is_clicked() {
    let mut h = with_points(&FOUR);
    key(&mut h, Key::Num5);
    let rail = "Select - Rectangle: Click a point, or drag a box. Click for more modes; Del removes, arrows nudge.";
    press(&mut h, rail);
    shot(&mut h, "22-picker");
    let way = h.get_by_role_and_label(Role::Button, "Whole series - Click any point \u{2192} select the whole series").rect().center();
    h.hover_at(way);
    h.step();
    h.drag_at(way);
    h.step();
    h.drop_at(way);
    h.run_steps(3);
    click(&mut h, FOUR[0].0, FOUR[0].1);
    assert_eq!(h.state().w.selected.len(), 4);
}

#[test]
fn the_wheel_zooms_about_the_pointer() {
    let mut h = with_points(&FOUR[..1]);
    let p = at(&h, 640.0, 207.0);
    go(&mut h, p);
    for _ in 0..4 {
        h.event(Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: vec2(0.0, 1.0), modifiers: Modifiers::NONE, phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel });
        h.run_steps(20);
    }
    // four notches of a browser's 100
    assert!((h.state().w.view.scale - 0.4f64.exp()).abs() < 0.03, "{}", h.state().w.view.scale);
    assert!((at(&h, 640.0, 207.0) - p).length() < 1.0);
}
