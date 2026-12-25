//! PlotTracer. `plottracer FILE` opens an image or a project; `command_line` has the commands without a window. In a browser it draws in the page's canvas (`rust/web`).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(target_arch = "wasm32")]
fn main() {
    use wasm_bindgen::JsCast as _;
    console_error_panic_hook::set_once();
    // the models' worker runs this same program, and has no page to draw
    if web_sys::window().is_none() {
        return;
    }
    wasm_bindgen_futures::spawn_local(async {
        let page = web_sys::window().and_then(|w| w.document()).expect("a page");
        let canvas = page.get_element_by_id("plottracer").and_then(|c| c.dyn_into::<web_sys::HtmlCanvasElement>().ok()).expect("the page's canvas");
        let started = eframe::WebRunner::new()
            .start(canvas.clone(), eframe::WebOptions::default(), Box::new(|cc| {
                plottracer_app::web::take_pastes(cc.egui_ctx.clone());
                let mut app = plottracer_app::app::PlotTracerApp::new(cc);
                app.use_config_dir(plottracer_app::web::OWN_FILES.into());
                app.use_models(plottracer_models::Models);
                let ctx = cc.egui_ctx.clone();
                plottracer_models::Models.redraw_with(move || ctx.request_repaint());
                Ok(Box::new(app))
            }))
            .await;
        let Some(note) = page.get_element_by_id("note") else { return };
        match started {
            Ok(()) => note.remove(),
            Err(_) => note.set_text_content(Some("PlotTracer could not start: this browser gives it neither WebGPU nor WebGL.")),
        }
        // so that a paste or a key works before the first click
        let _ = canvas.focus();
        plottracer_app::web::ask_before_leaving();
    });
}

/// How long the models may take to give the graphics card back once the program is done.
#[cfg(not(target_arch = "wasm32"))]
const CLOSES_WITHIN: std::time::Duration = std::time::Duration::from_secs(10);

/// A program with a window has no console of its own on Windows: the one it was started from takes its words.
#[cfg(windows)]
fn write_to_the_console() {
    use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
    // SAFETY: no pointers; where there is no such console it fails and changes nothing
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    let models = plottracer_models::Models::new(plottracer_models::reader::ModelDirs::find(), plottracer_app::settings::config_dir());
    if plottracer_app::command_line::is_command(&args) {
        #[cfg(windows)]
        write_to_the_console();
        let code = plottracer_app::command_line::run(&args, || models.clone(), &mut std::io::stdout(), &mut std::io::stderr());
        models.close(CLOSES_WITHIN);
        std::process::exit(code);
    }
    let file = std::env::args_os().nth(1);
    // the window's own icon: Windows and X11 show it, a Mac puts it in the Dock
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../../../../build/icons/256x256.png")).unwrap_or_default();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_icon(icon).with_title("PlotTracer").with_app_id("io.katalystnord.plottracer").with_inner_size([1440.0, 940.0]).with_min_inner_size([900.0, 600.0]),
        ..Default::default()
    };
    let of_the_window = models.clone();
    let ended = eframe::run_native(
        "PlotTracer",
        options,
        Box::new(move |cc| {
            let mut app = plottracer_app::app::PlotTracerApp::new(cc);
            if let Some(dir) = plottracer_app::settings::config_dir() {
                app.use_config_dir(dir);
            }
            app.use_models(of_the_window);
            if let Some(f) = file {
                app.open_path(std::path::Path::new(&f));
            }
            Ok(Box::new(app))
        }),
    );
    models.close(CLOSES_WITHIN);
    ended
}
