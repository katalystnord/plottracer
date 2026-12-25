//! Driving the window in a test, clicking only what is on screen.
#![allow(dead_code)]

#[path = "../driver/mod.rs"]
mod driver;

use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use plottracer_app::app::PlotTracerApp;
use plottracer_engine::canvas_view::image_to_screen;
use std::path::PathBuf;

pub type App<'a> = Harness<'a, PlotTracerApp>;

pub fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

pub fn open<'a>() -> App<'a> {
    let mut h = Harness::builder().with_size(egui::vec2(1440.0, 940.0)).wgpu_setup(driver::gpu()).build_eframe(|cc| PlotTracerApp::new(cc));
    h.run_steps(3);
    h
}

/// Pictures go to `target/screenshots`.
pub fn shot(h: &mut App, name: &str) {
    let out = repo().join("rust/target/screenshots");
    std::fs::create_dir_all(&out).unwrap();
    // to look at: a graphics card in software can take too long over it
    if let Ok(picture) = h.render() {
        picture.save(out.join(format!("{name}.png"))).unwrap();
    }
}

/// Where an image pixel is in the window.
pub fn at(h: &App, x: f64, y: f64) -> egui::Pos2 {
    let (sx, sy) = image_to_screen(h.state().w.view, x, y);
    h.state().canvas_origin() + egui::vec2(sx as f32, sy as f32)
}

pub fn click_figure(h: &mut App, x: f64, y: f64) {
    let p = at(h, x, y);
    h.hover_at(p);
    h.step();
    h.drag_at(p);
    h.step();
    h.drop_at(p);
    h.run_steps(3);
}

pub fn drag_figure(h: &mut App, from: (f64, f64), to: (f64, f64)) {
    let (a, b) = (at(h, from.0, from.1), at(h, to.0, to.1));
    h.hover_at(a);
    h.step();
    h.drag_at(a);
    h.step();
    h.hover_at(a + (b - a) / 2.0);
    h.step();
    h.hover_at(b);
    h.step();
    h.drop_at(b);
    h.run_steps(3);
}

pub fn press(h: &mut App, label: &str) {
    h.get_by_role_and_label(Role::Button, label).click();
    h.run_steps(4);
}

/// Type into the box in hand, over what is in it.
pub fn type_over(h: &mut App, v: &str) {
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.event(egui::Event::Text(v.into()));
    h.run_steps(2);
}

pub fn type_value(h: &mut App, v: &str) {
    type_over(h, v);
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
}

/// Open a bundled example from Help, as a user does.
pub fn open_example(h: &mut App, name: &str) {
    press(h, "Help (F1)");
    press(h, name);
}

pub fn capture(h: &mut App) {
    press(h, "Capture figure");
    driver::say_yes(h);
}

/// Two known values on each axis, clicked on the figure and typed.
pub fn calibrate_xy(h: &mut App, x1: (f64, f64, &str), x2: (f64, f64, &str), y1: &str, y2: (f64, f64, &str)) {
    click_figure(h, x1.0, x1.1);
    type_value(h, x1.2);
    click_figure(h, x2.0, x2.1);
    type_value(h, x2.2);
    type_value(h, y1);
    click_figure(h, y2.0, y2.1);
    type_value(h, y2.2);
    // the rail's tool has the same name; the card's own button is to its right
    let (_, card) = h.query_all_by_role_and_label(Role::Button, "Calibrate").map(|n| (n.rect().left(), n)).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
    card.click();
    h.run_steps(3);
    if !h.state().w.session.is_calibrated() {
        shot(h, "not-calibrated");
        panic!("not calibrated: see not-calibrated.png");
    }
}
