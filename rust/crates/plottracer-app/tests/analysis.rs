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
    press(&mut h, "Colour");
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
    press(&mut h, "Edit image (rotate / flip)");
    press(&mut h, "Rotate \u{21bb}");
    let size = |h: &App| h.state().w.image.as_ref().map(|i| (i.width, i.height)).unwrap();
    assert_eq!((size(&h), read(&h)), ((700, 900), before.clone()));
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
    press(&mut h, "Edit image (rotate / flip)");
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
