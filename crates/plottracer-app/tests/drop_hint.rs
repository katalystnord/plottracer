//! What an empty window says while a file is held over it (`ImageCanvas.tsx`). A real drop under Wayland is driven by
//! `tests/wayland/drop.py`.

mod driver;

use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use plottracer_app::app::PlotTracerApp;

#[test]
fn the_hint_takes_the_place_of_the_first_words() {
    let mut h = Harness::builder().with_size(egui::vec2(1440.0, 940.0)).wgpu_setup(driver::gpu()).build_eframe(|cc| PlotTracerApp::new(cc));
    h.run_steps(3);
    let first_words = "Open an image to start digitizing";
    h.get_by_label(first_words);
    h.input_mut().hovered_files.push(Default::default());
    h.run_steps(2);
    assert!(h.query_by_label(first_words).is_none(), "the hint is drawn there");
    h.input_mut().hovered_files.clear();
    h.run_steps(2);
    h.get_by_label(first_words);
}
