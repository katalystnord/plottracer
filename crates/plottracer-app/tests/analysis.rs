//! The ruler, Curve Fit, Geometry, Edit image and Grid Removal, driven as a user drives them.

mod common;

use common::*;
use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;

/// The scatter example, calibrated on its own axes: x 0 to 10, y 0 to 120 at the corners of its frame.
fn scatter() -> App<'static> {
    let mut h = open();
    open_example(&mut h, "Scatter - modulus vs. crosslinker");
    capture(&mut h);
    // the bottom bar's first step
    assert!(h.query_by_label_contains("Mark the data area: drag a box").is_some());
    drag_figure(&mut h, (78.0, 39.0), (875.0, 637.0));
    calibrate_xy(&mut h, (78.0, 637.0, "0"), (875.0, 637.0, "10"), "0", (78.0, 39.0, "120"));
    h
}

fn place_points(h: &mut App, points: &[(f64, f64)]) {
    h.state_mut().w.set_mode(plottracer_engine::tool_mode::ToolMode::PlacePoint);
    h.run_steps(2);
    for &(x, y) in points {
        click_figure(h, x, y);
    }
    assert_eq!(h.state().w.session.get_data_points().len(), points.len());
}

#[test]
fn measure_a_slope_a_distance_an_area_and_a_color() {
    let mut h = scatter();
    press(&mut h, "Measure");
    assert!(h.query_by_label("No measurements yet.").is_some());
    click_figure(&mut h, 200.0, 440.0);
    click_figure(&mut h, 500.0, 200.0);
    assert!(h.state().w.measure_views()[0].value.starts_with("slope "));

    press(&mut h, "Distance");
    click_figure(&mut h, 300.0, 600.0);
    click_figure(&mut h, 600.0, 600.0);
    press(&mut h, "Set scale");
    click_figure(&mut h, 100.0, 100.0);
    click_figure(&mut h, 200.0, 100.0);
    shot(&mut h, "measure-scale");
    type_value(&mut h, "10");
    assert_eq!(h.state().w.measures.scale.as_ref().map(|s| (s.unit_per_px * 1000.0).round()), Some(100.0));

    press(&mut h, "Area");
    for (x, y) in [(600.0, 100.0), (800.0, 100.0), (800.0, 300.0)] {
        click_figure(&mut h, x, y);
    }
    shot(&mut h, "measure-area-open");
    press(&mut h, "Finish");
    press(&mut h, "Color");
    click_figure(&mut h, 700.0, 500.0);
    assert_eq!(h.state().w.measures.list.len(), 4);

    // a recorded corner is picked by clicking it, and the click records nothing
    click_figure(&mut h, 800.0, 300.0);
    assert_eq!(h.state().w.measures.list.len(), 4);
    assert!(h.state().w.ruler.active.is_some());
    shot(&mut h, "measure");

    h.query_all_by_role_and_label(Role::Button, "Delete").min_by(|a, b| b.rect().top().total_cmp(&a.rect().top())).unwrap().click();
    h.run_steps(3);
    assert_eq!(h.state().w.measures.list.len(), 3);
    press(&mut h, "Undo (Ctrl+Z)");
    assert_eq!(h.state().w.measures.list.len(), 4);
}

#[test]
fn fit_a_curve_and_read_its_geometry() {
    let mut h = scatter();
    place_points(&mut h, &[(150.0, 550.0), (300.0, 420.0), (450.0, 330.0), (600.0, 260.0), (750.0, 220.0)]);
    press(&mut h, "Curve Fit");
    press(&mut h, "Fit");
    let fit = h.state().w.analysis.fit.clone().unwrap();
    assert_eq!(fit.degree, 1.0);
    shot(&mut h, "curve-fit");
    h.get_by_role_and_label(Role::CheckBox, "Restrict").click();
    h.run_steps(3);
    press(&mut h, "Fit");
    assert!(h.query_by_label_contains("Enter a valid x-range").is_some());
    shot(&mut h, "curve-fit-refused");

    press(&mut h, "Geometry");
    h.get_by_role_and_label(Role::CheckBox, "Closed curve").click();
    h.run_steps(3);
    press(&mut h, "Compute");
    assert!(h.query_by_label_contains("Arc length").is_some());
    let toggle = h.get_by_label("Per-point table (5)");
    toggle.click();
    h.run_steps(3);
    shot(&mut h, "geometry");

    // the drawn curve is a way back to what it was made with
    press(&mut h, "Geometry");
    assert!(h.query_by_role_and_label(Role::Button, "Fit").is_none());
    let y = fit.coefficients[0] + fit.coefficients[1] * 5.0;
    click_figure(&mut h, 78.0 + 797.0 / 2.0, 637.0 - y / 120.0 * 598.0);
    assert!(h.query_by_role_and_label(Role::Button, "Fit").is_some());
}

#[test]
fn rotate_crop_and_straighten_the_picture() {
    let mut h = scatter();
    place_points(&mut h, &[(300.0, 420.0)]);
    let read = |h: &App| h.state().w.session.get_data_points()[0].data.clone().unwrap().iter().map(|v| (v * 1e4).round()).collect::<Vec<_>>();
    let before = read(&h);
    press(&mut h, "Edit image (crop, rotate, flip, straighten)");
    press(&mut h, "Rotate \u{21bb}");
    let size = |h: &App| h.state().w.image.as_ref().map(|i| (i.width, i.height)).unwrap();
    assert_eq!((size(&h), read(&h)), ((700, 900), before.clone()));
    // it went round with the picture, rather than staying where it was with its old reading
    let p = h.state().w.session.get_data_points()[0].clone();
    assert!((p.px - 280.0).abs() < 1.5 && (p.py - 300.0).abs() < 1.5, "{} {}", p.px, p.py);
    shot(&mut h, "image-rotated");
    press(&mut h, "Undo (Ctrl+Z)");
    assert_eq!(size(&h), (900, 700));

    press(&mut h, "Crop\u{2026}");
    assert!(h.query_by_label("Drag a rectangle over the area to keep.").is_some());
    drag_figure(&mut h, (20.0, 20.0), (890.0, 690.0));
    shot(&mut h, "image-crop");
    press(&mut h, "Apply crop");
    let (cw, ch) = size(&h);
    assert!((868..=872).contains(&cw) && (668..=672).contains(&ch), "{cw}x{ch}");
    assert_eq!(read(&h), before);

    h.state_mut().w.image_editing.angle = 8.0;
    h.run_steps(3);
    shot(&mut h, "image-straighten");
    press(&mut h, "Auto-straighten");
    assert!(h.state().w.image_editing.angle.abs() < 0.2, "the figure is level already");
}

#[test]
fn a_crop_can_start_under_the_card() {
    let mut h = scatter();
    press(&mut h, "Edit image (crop, rotate, flip, straighten)");
    press(&mut h, "Crop\u{2026}");
    let under = h.get_by_role_and_label(Role::Label, "Straighten").rect().center();
    assert!(under.x > h.state().canvas_origin().x);
    h.hover_at(under);
    h.step();
    h.drag_at(under);
    h.step();
    h.hover_at(under + egui::vec2(200.0, 100.0));
    h.step();
    h.drop_at(under + egui::vec2(200.0, 100.0));
    h.run_steps(3);
    assert!(h.state().w.image_editing.crop_rect.is_some());
}

#[test]
fn the_grid_goes_and_the_color_is_picked_off_the_figure() {
    let mut h = scatter();
    press(&mut h, "Grid Removal");
    shot(&mut h, "grid-removal");
    press(&mut h, "Pick from image");
    // one of the light lines across the plot
    let img = h.state().w.image.clone().unwrap();
    let shade = |i: &plottracer_app::raster::Raster, y: usize| i.rgba[(y * i.width + 500) * 4];
    let y = (330..350).min_by_key(|&y| shade(&img, y)).unwrap();
    assert!(shade(&img, y) < 250);
    click_figure(&mut h, 500.0, y as f64);
    let color = h.state().w.grid_removal.color.clone();
    assert_ne!(color, "#e6e6e6");
    press(&mut h, "Grid Removal");
    press(&mut h, "Remove grid lines");
    for _ in 0..200 {
        h.step();
        if !h.state().w.grid_removal.is_working() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    shot(&mut h, "grid-removed");
    assert_eq!(shade(&h.state().w.image.clone().unwrap(), y), 255);
    // the axis line is darker than the tolerance reaches
    assert_eq!(shade(&h.state().w.image.clone().unwrap(), 637), shade(&img, 637));
    shot(&mut h, "grid-removed");
}

#[test]
fn the_ruler_by_keyboard_and_by_the_right_button() {
    let mut h = scatter();
    press(&mut h, "Measure");
    press(&mut h, "Angle");
    for (x, y) in [(300.0, 300.0), (500.0, 300.0), (300.0, 100.0)] {
        click_figure(&mut h, x, y);
    }
    assert_eq!(h.state().w.measure_views()[0].value, "90\u{b0}");
    // the corner is picked, then moved from the keys; the value follows
    click_figure(&mut h, 500.0, 300.0);
    for _ in 0..3 {
        h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::ArrowDown);
        h.run_steps(2);
    }
    assert_ne!(h.state().w.measure_views()[0].value, "90\u{b0}");
    h.key_press(egui::Key::Delete);
    h.run_steps(3);
    assert!(h.state().w.measures.list.is_empty());

    press(&mut h, "Area");
    for (x, y) in [(400.0, 100.0), (600.0, 100.0), (600.0, 300.0)] {
        click_figure(&mut h, x, y);
    }
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(h.state().w.measures.list.len(), 1);
    // half a measurement is dropped by Escape
    click_figure(&mut h, 700.0, 500.0);
    assert_eq!(h.state().w.ruler.pending.len(), 1);
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(h.state().w.ruler.pending.is_empty());

    let p = at(&h, 600.0, 300.0);
    h.hover_at(p);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Secondary, pressed, modifiers: Default::default() });
        h.run_steps(2);
    }
    h.run_steps(2);
    shot(&mut h, "measure-menu");
    h.get_by_label("Delete measurement").click();
    h.run_steps(4);
    assert!(h.state().w.measures.list.is_empty());
}

#[test]
fn geometry_with_nothing_left_to_measure_says_so_in_the_bottom_bar() {
    let mut h = scatter();
    place_points(&mut h, &[(300.0, 420.0), (600.0, 260.0)]);
    press(&mut h, "Geometry");
    press(&mut h, "Compute");
    press(&mut h, "Geometry");
    h.state_mut().w.set_mode(plottracer_engine::tool_mode::ToolMode::PlacePoint);
    h.run_steps(2);
    click_figure(&mut h, 600.0, 260.0);
    h.key_press(egui::Key::Delete);
    h.run_steps(4);
    assert_eq!(h.state().w.session.get_data_points().len(), 1);
    shot(&mut h, "geometry-stale");
    assert!(h.query_by_label("Series 1 \u{b7} geometry can\u{2019}t recompute - Need at least 2 points to compute geometry statistics.").is_some());
}

#[test]
fn a_straightened_picture_carries_its_readings() {
    let mut h = scatter();
    place_points(&mut h, &[(300.0, 420.0)]);
    let read = |h: &App| h.state().w.session.get_data_points()[0].data.clone().unwrap();
    let before = read(&h);
    press(&mut h, "Edit image (crop, rotate, flip, straighten)");
    let track = h.get_by_role_and_label(Role::Slider, "Straighten").rect();
    let to = track.left() + track.width() * 0.7;
    for (x, down) in [(track.center().x, true), (to, false)] {
        let p = egui::pos2(x, track.center().y);
        h.hover_at(p);
        h.step();
        if down { h.drag_at(p) } else { h.drop_at(p) }
        h.run_steps(2);
    }
    assert!(h.state().w.image_editing.angle > 3.0);
    press(&mut h, "Apply angle");
    assert_eq!(h.state().w.image_editing.angle, 0.0);
    assert!(h.state().w.image.as_ref().unwrap().width > 900);
    let p = h.state().w.session.get_data_points()[0].clone();
    assert!((p.px - 300.0).hypot(p.py - 420.0) > 5.0, "the point went with the picture");
    let after = read(&h);
    assert!((before[0] - after[0]).abs() < 1e-6 && (before[1] - after[1]).abs() < 1e-6, "{before:?} {after:?}");
    shot(&mut h, "image-straightened");
}

#[test]
fn escape_closes_the_flyout_first_and_the_picked_point_after_it() {
    let mut h = scatter();
    place_points(&mut h, &[(200.0, 500.0), (400.0, 400.0), (600.0, 300.0)]);
    let picked = h.state().w.active_point;
    assert!(picked.is_some());
    press(&mut h, "Curve Fit");
    assert!(h.query_by_role_and_label(Role::Button, "Fit").is_some());
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(h.query_by_role_and_label(Role::Button, "Fit").is_none());
    assert_eq!(h.state().w.active_point, picked);
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert_eq!(h.state().w.active_point, None);
}
