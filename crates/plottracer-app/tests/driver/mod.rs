//! Drives the window over the bundled figures, by the pointer and the keyboard only.
#![allow(dead_code)]

use egui::accesskit::Role;
use egui::{vec2, Key, Modifiers, Pos2};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use plottracer_app::app::PlotTracerApp;
use plottracer_app::workspace::Workspace;
use plottracer_engine::canvas_view::image_to_screen;
use serde_json::Value;
use std::path::PathBuf;

pub fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub fn truth(sample: &str) -> Value {
    serde_json::from_slice(&std::fs::read(repo().join(format!("samples/{sample}.truth.json"))).unwrap()).unwrap()
}

/// Whether this computer draws a picture in the time a test waits for one. All that the tests before it handed to the
/// shared device comes first, which can take a Windows machine without a graphics card longer than that: so it is
/// waited for here. Where the picture still does not come, a test that needs it says so and stops there. Anywhere else
/// than on Windows that is a fault.
pub fn draws<S>(h: &mut Harness<'_, S>) -> bool {
    use eframe::{egui_wgpu::WgpuSetup, wgpu::PollType};
    if !cfg!(windows) {
        return true;
    }
    let start = std::time::Instant::now();
    if let WgpuSetup::Existing(one) = gpu() {
        one.queue.submit([]);
        let _ = one.device.poll(PollType::Wait { submission_index: None, timeout: Some(std::time::Duration::from_secs(120)) });
    }
    let waited = start.elapsed();
    let drawn = (0..3).any(|_| h.render().is_ok());
    eprintln!("{}: waited {waited:?}, then drew for {:?}", if drawn { "DRAWN" } else { "NOT TESTED, too slow at drawing" }, start.elapsed() - waited);
    drawn
}

/// One graphics device for a whole test program. With one a test, made and dropped side by side on several threads,
/// the program now and then crashed inside the Vulkan loader.
pub fn gpu() -> eframe::egui_wgpu::WgpuSetup {
    use eframe::egui_wgpu::{RendererOptions, WgpuSetup, WgpuSetupExisting};
    static ONE: std::sync::OnceLock<WgpuSetupExisting> = std::sync::OnceLock::new();
    let one = ONE.get_or_init(|| {
        // OpenGL cannot be shared between threads
        let new = || {
            let WgpuSetup::CreateNew(mut new) = egui_kittest::wgpu::default_wgpu_setup() else { unreachable!() };
            new.instance_descriptor.backends = eframe::wgpu::Backends::PRIMARY;
            new
        };
        let instance = eframe::wgpu::Instance::new(new().instance_descriptor);
        let made = egui_kittest::wgpu::create_render_state(WgpuSetup::CreateNew(new()), RendererOptions::PREDICTABLE);
        WgpuSetupExisting { instance, adapter: made.adapter, device: made.device, queue: made.queue }
    });
    WgpuSetup::Existing(one.clone())
}

/// A window on the shared device, its drawing prepared while no other window's is. Prepared side by side, the tests on
/// Windows crashed about once in a thousand runs, with a shader being compiled (Microsoft's d3dcompiler_47) on another
/// thread. The app itself prepares its drawing once.
pub fn on_gpu<S>(window: egui_kittest::HarnessBuilder<S>) -> egui_kittest::HarnessBuilder<S> {
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _held = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    window.wgpu_setup(gpu())
}

pub struct App(pub Harness<'static, PlotTracerApp>);

/// A walk that stops leaves the window as it was.
impl Drop for App {
    fn drop(&mut self) {
        if std::thread::panicking() {
            let at = std::thread::current().name().unwrap_or("walk").to_string();
            // a panic that got out of here would end every other test with it
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.shot(&format!("failed-{at}"))));
        }
    }
}

impl App {
    /// A bundled figure under this graph type, picked in the top bar, and captured.
    pub fn over(kind: &str, sample: &str) -> App {
        let mut a = App::opened(kind, &repo().join(format!("samples/{sample}.png")));
        if !matches!(kind, "XY" | "Histogram" | "Contour" | "Area") && !sample.starts_with("bar") {
            a.clear_of_the_card();
        }
        a
    }

    pub fn opened(kind: &str, file: &std::path::Path) -> App {
        App::opened_at(kind, file, 1.0)
    }

    /// The same on a screen with this many pixels to a point.
    pub fn opened_at(kind: &str, file: &std::path::Path, pixels: f32) -> App {
        let mut a = App::uncaptured(kind, file, pixels);
        a.press("Capture figure");
        a.say_yes();
        assert!(a.w().figure_captured);
        a
    }

    /// Opened, and not captured yet: the first thing a user sees of it.
    pub fn uncaptured(kind: &str, file: &std::path::Path, pixels: f32) -> App {
        let mut h = on_gpu(Harness::builder().with_size(vec2(1440.0, 940.0)).with_pixels_per_point(pixels).with_step_dt(1.0 / 60.0)).build_eframe(|cc| PlotTracerApp::new(cc));
        h.run_steps(3);
        let mut a = App(h);
        if kind != "XY" {
            a.press("XY");
            a.press(kind);
        }
        a.0.state_mut().open_path(file);
        a.0.run_steps(4);
        if kind != "XY" {
            // a type picked is a change like any other, so opening a figure asks about it
            a.say_yes();
        }
        // a PDF's page is drawn off the drawing thread
        for _ in 0..500 {
            if a.w().image.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
            a.0.step();
        }
        a.0.run_steps(3);
        a
    }

    pub fn w(&self) -> &Workspace {
        &self.0.state().w
    }

    pub fn shot(&mut self, name: &str) {
        let out = repo().join("target/screenshots");
        std::fs::create_dir_all(&out).unwrap();
        // for a person to look at, never what a test is about: a graphics card in software can take too long over it
        match self.0.render() {
            Ok(picture) => picture.save(out.join(format!("{name}.png"))).unwrap(),
            Err(e) => eprintln!("no picture {name}: {e}"),
        }
    }

    fn button(&self, name: &str) -> Pos2 {
        // the rail names its tools as cards name their endings: the card's is further right
        let found = self.0.query_all_by_role_and_label(Role::Button, name).map(|n| n.rect().center());
        found.max_by(|a, b| a.x.total_cmp(&b.x)).unwrap_or_else(|| panic!("no button {name:?} on screen"))
    }

    pub fn press_at(&mut self, at: Pos2, times: usize) {
        self.0.hover_at(at);
        self.0.step();
        for _ in 0..times {
            self.0.drag_at(at);
            self.0.step();
            self.0.drop_at(at);
            self.0.step();
        }
        self.0.run_steps(3);
    }

    /// A press with keys held down on the keyboard.
    pub fn press_with(&mut self, pos: Pos2, modifiers: Modifiers) {
        self.0.event(egui::Event::ModifiersChanged(modifiers));
        self.0.event(egui::Event::PointerMoved(pos));
        self.0.step();
        for pressed in [true, false] {
            self.0.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers });
            self.0.step();
        }
        self.0.event(egui::Event::ModifiersChanged(Modifiers::NONE));
        self.0.run_steps(3);
    }

    /// Agree to the question on screen, on the button named for what it does.
    pub fn say_yes(&mut self) {
        say_yes(&mut self.0);
    }

    pub fn asked(&self) -> bool {
        self.w().confirm.is_some()
    }

    pub fn press(&mut self, name: &str) {
        self.press_at(self.button(name), 1);
    }

    pub fn double(&mut self, name: &str) {
        self.press_at(self.button(name), 2);
    }

    pub fn tick(&mut self, role: Role, name: &str) {
        let at = self.0.get_by_role_and_label(role, name).rect().center();
        self.press_at(at, 1);
    }

    pub fn has(&self, name: &str) -> bool {
        self.0.query_all_by_label_contains(name).next().is_some()
    }

    pub fn screen(&self, x: f64, y: f64) -> Pos2 {
        let (sx, sy) = image_to_screen(self.w().view, x, y);
        self.0.state().canvas_origin() + vec2(sx as f32, sy as f32)
    }

    pub fn click(&mut self, x: f64, y: f64) {
        self.press_at(self.screen(x, y), 1);
    }

    pub fn drag(&mut self, from: (f64, f64), to: (f64, f64)) {
        let (a, b) = (self.screen(from.0, from.1), self.screen(to.0, to.1));
        self.drag_screen(a, b);
    }

    pub fn drag_screen(&mut self, a: Pos2, b: Pos2) {
        self.0.hover_at(a);
        self.0.step();
        self.0.drag_at(a);
        self.0.step();
        for t in [0.3, 0.7, 1.0] {
            self.0.hover_at(a + (b - a) * t);
            self.0.step();
        }
        self.0.drop_at(b);
        self.0.run_steps(3);
    }

    /// Zoom out with the wheel, toward the bottom of the picture, so the card stands clear of the figure.
    pub fn clear_of_the_card(&mut self) {
        let v = self.w().view;
        let img = self.w().image.as_ref().unwrap();
        let (at, img_top) = (self.screen(img.width as f64 / 2.0, img.height as f64 - 4.0), img.height as f64 * 0.04);
        self.0.hover_at(at);
        self.0.step();
        // how tall the card is depends on the desktop's font
        let covered = |a: &App| {
            let card = a.0.ctx.memory(|m| m.area_rect(egui::Id::unique("calibration"))).map_or(0.0, |r| r.bottom() + 4.0);
            a.w().view.scale > v.scale * 0.5 && a.screen(0.0, img_top).y < card
        };
        while self.w().view.scale > v.scale * 0.62 || covered(self) {
            self.0.event(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, -30.0), modifiers: Modifiers::NONE, phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel });
            self.0.run_steps(12);
        }
    }

    /// Type over what the box in hand holds, and press Enter.
    pub fn enter(&mut self, text: &str) {
        self.0.key_press_modifiers(Modifiers::COMMAND, Key::A);
        self.0.step();
        if text.is_empty() {
            self.0.key_press(Key::Delete);
        } else {
            self.0.event(egui::Event::Text(text.into()));
        }
        self.0.step();
        self.0.key_press(Key::Enter);
        self.0.run_steps(3);
    }

    /// The data area, as the first prompt asks.
    pub fn mark(&mut self, a: (f64, f64), b: (f64, f64)) {
        assert!(self.has("Mark the data area: drag a box"), "the prompt asks for the data area");
        self.drag(a, b);
        assert!(self.w().session.get_data_area().is_some());
    }

    /// One step of the walk: the step the card asks for must be this one.
    pub fn step(&mut self, key: &str, at: (f64, f64), values: &[&str]) {
        let now = self.w().session.get_current_step().map(|s| s.key);
        assert_eq!(now.as_deref(), Some(key), "the step asked for");
        if self.w().session.get_pending_pixel().is_none() {
            self.click(at.0, at.1);
        }
        for v in values {
            self.enter(v);
        }
        assert!(self.w().session.get_placed_points().has(key), "{key} was not placed");
    }

    /// Walk the figure's own published anchors, in the order the card asks.
    pub fn walk_anchors(&mut self, t: &Value) {
        let a = &t["calibration"]["anchors"];
        while let Some(s) = self.w().session.get_current_step() {
            let k = &a[&s.key];
            assert!(k.is_object(), "no anchor for {}", s.key);
            let value = k["value"].as_f64().map(|v| v.to_string());
            let values: Vec<&str> = if s.value_fields.is_empty() { vec![] } else { vec![value.as_deref().unwrap()] };
            self.step(&s.key, px(k), &values);
        }
    }

    pub fn calibrate(&mut self) {
        self.press("Calibrate");
        assert!(self.w().session.is_calibrated(), "{:?}", self.w().session.get_calibration_error());
    }

    /// Add points with the tool a user takes for it.
    pub fn place(&mut self, at: &[(f64, f64)]) {
        self.press("Data extraction");
        self.press("Place points");
        for &(x, y) in at {
            self.click(x, y);
        }
    }

    /// The calibration's reading of a pixel.
    pub fn reads(&self, x: f64, y: f64) -> Vec<f64> {
        self.w().session.data_projector().map(|p| plottracer_engine::heatmap_run::DataProjector::pixel_to_data(&p, x, y)).unwrap_or_default()
    }
}

pub fn px(v: &Value) -> (f64, f64) {
    (v["px"].as_f64().unwrap(), v["py"].as_f64().unwrap())
}

pub fn close(got: f64, want: f64, within: f64) {
    assert!((got - want).abs() <= within, "{got} is not {want} within {within}");
}

/// Agree to the question on screen, on the button named for what it does.
pub fn say_yes(h: &mut Harness<'_, PlotTracerApp>) {
    let yes = h.state().w.confirm.as_ref().expect("a question is up").words().2;
    h.get_all_by_role_and_label(Role::Button, yes).last().unwrap().click();
    h.run_steps(4);
}
