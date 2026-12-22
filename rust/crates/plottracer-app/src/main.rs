//! PlotTracer. `plottracer FILE` opens an image or a project.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> eframe::Result {
    let file = std::env::args_os().nth(1);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("PlotTracer").with_app_id("io.katalystnord.plottracer-rust").with_inner_size([1440.0, 940.0]).with_min_inner_size([900.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        "PlotTracer",
        options,
        Box::new(move |cc| {
            let mut app = plottracer_app::app::PlotTracerApp::new(cc);
            if let Some(dir) = plottracer_app::settings::config_dir() {
                app.use_config_dir(dir);
            }
            app.use_models(plottracer_models::Models::new(plottracer_models::reader::ModelDirs::find(), plottracer_app::settings::config_dir()));
            if let Some(f) = file {
                app.open_path(std::path::Path::new(&f));
            }
            Ok(Box::new(app))
        }),
    )
}
