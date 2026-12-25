//! The window driven as a user drives it, clicking only what is on screen. Pictures go to `target/screenshots`.

mod driver;

use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use plottracer_app::app::PlotTracerApp;
use plottracer_engine::canvas_view::image_to_screen;
use std::path::PathBuf;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn shot(h: &mut Harness<'_, PlotTracerApp>, name: &str) {
    let out = repo().join("rust/target/screenshots");
    std::fs::create_dir_all(&out).unwrap();
    // to look at: a graphics card in software can take too long over it
    if let Ok(picture) = h.render() {
        picture.save(out.join(format!("{name}.png"))).unwrap();
    }
}

fn click_figure(h: &mut Harness<'_, PlotTracerApp>, x: f64, y: f64) {
    let (sx, sy) = image_to_screen(h.state().w.view, x, y);
    let origin = h.state().canvas_origin();
    let at = origin + egui::vec2(sx as f32, sy as f32);
    h.hover_at(at);
    h.step();
    h.drag_at(at);
    h.step();
    h.drop_at(at);
    h.run_steps(3);
}

fn type_value(h: &mut Harness<'_, PlotTracerApp>, v: &str) {
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.event(egui::Event::Text(v.into()));
    h.step();
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
}

#[test]
fn open_capture_calibrate_and_place_a_point() {
    let mut h = Harness::builder().with_size(egui::vec2(1440.0, 940.0)).wgpu_setup(driver::gpu()).build_eframe(|cc| PlotTracerApp::new(cc));
    h.run_steps(3);
    shot(&mut h, "01-empty");
    h.get_by_role_and_label(Role::Button, "Open Image\u{2026}");
    h.get_by_label("Open an image to start digitizing");
    assert_eq!(h.state().w.mode, plottracer_engine::tool_mode::ToolMode::Calibrate, "the tool the first figure needs is the one in hand");

    let fig = repo().join("samples/errorbar-tensile-cure.png");
    h.state_mut().open_path(&fig);
    h.run_steps(4);
    shot(&mut h, "02-opened");
    h.get_by_role_and_label(Role::Button, "Capture figure").click();
    h.run_steps(3);
    shot(&mut h, "03-question");
    driver::say_yes(&mut h);
    h.run_steps(3);
    assert!(h.state().w.figure_captured);

    let (iw, ih) = h.state().w.image.as_ref().map(|i| (i.width as f64, i.height as f64)).unwrap();
    let (l, r, t, b) = (iw * 0.2, iw * 0.8, ih * 0.2, ih * 0.8);
    // the first prompt asks for the data area
    let corner = |h: &Harness<'_, PlotTracerApp>, x: f64, y: f64| {
        let (sx, sy) = image_to_screen(h.state().w.view, x, y);
        h.state().canvas_origin() + egui::vec2(sx as f32, sy as f32)
    };
    let (from, to) = (corner(&h, l, t), corner(&h, r, b));
    h.hover_at(from);
    h.step();
    h.drag_at(from);
    h.step();
    h.hover_at(to);
    h.step();
    h.drop_at(to);
    h.run_steps(3);
    assert!(h.state().w.session.get_data_area().is_some());
    click_figure(&mut h, l, b);
    shot(&mut h, "04-first-value");
    type_value(&mut h, "0");
    click_figure(&mut h, r, b);
    type_value(&mut h, "10");
    type_value(&mut h, "0");
    click_figure(&mut h, l, t);
    type_value(&mut h, "100");
    shot(&mut h, "05-ready");
    // the rail's tool has the same name; the card's button, to its right, is the one that ends the walk
    let (_, card) = h.query_all_by_role_and_label(Role::Button, "Calibrate").map(|n| (n.rect().left(), n)).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
    card.click();
    h.run_steps(3);
    assert!(h.state().w.session.is_calibrated(), "{:?}", h.state().w.session.get_calibration_error());

    h.get_by_role_and_label(Role::Button, "Data extraction").click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "Place points").click();
    h.run_steps(3);
    for (fx, fy) in [(0.35, 0.6), (0.5, 0.5), (0.65, 0.4)] {
        click_figure(&mut h, iw * fx, ih * fy);
    }
    shot(&mut h, "06-points");
    let pts = h.state().w.session.get_data_points();
    assert_eq!(pts.len(), 3);
    let d = pts[1].data.clone().unwrap();
    assert!((d[0] - 5.0).abs() < 0.05 && (d[1] - 50.0).abs() < 0.5, "{d:?}");
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    h.run_steps(3);
    assert_eq!(h.state().w.session.get_data_points().len(), 2);
}
