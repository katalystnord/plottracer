//! The graph type suggested for each of the bundled examples, with the models the Rust app ships.

use plottracer_models::reader::{About, ModelDirs};
use plottracer_models::{Models, Picture};

#[test]
fn the_examples_open_as_what_they_are() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let models = Models::new(ModelDirs::under(&root.join("rust/models")), None);
    let said = |file: &str| -> Option<&'static str> {
        let img = image::open(root.join("samples").join(file)).unwrap().to_rgba8();
        let read = move |r: &mut plottracer_models::reader::Reader, stop: &_| {
            r.suggest_type(&Picture::new(img.as_raw(), img.width() as usize, img.height() as usize).unwrap(), stop)
        };
        models.ask(About::GraphType, read, || {}).wait().unwrap()
    };
    let mut wrong = Vec::new();
    for f in std::fs::read_dir(root.join("samples")).unwrap() {
        let file = f.unwrap().file_name().into_string().unwrap();
        if !file.ends_with(".png") {
            continue;
        }
        let want = match file.split(['-', '.']).next().unwrap() {
            _ if file == "bar-box-plot-tensile-strength.png" => "boxplot",
            // the recorder's round paper is a type of its own, which the model was not taught
            "candlestick" | "circular" => continue,
            "categorical" | "errorbar" | "scatter" | "xy" => "xy",
            "donut" => "pie",
            "histogram" => "bar",
            t => t,
        };
        let got = said(&file);
        // these are too much like another type to be suggested; they may be, but not as something else
        let unsure = ["heatmap-assay-log.png", "heatmap-timecourse.png", "polar-diffusion-rate.png", "ternary-blend-composition.png"];
        if got != Some(want) && !(got.is_none() && unsure.contains(&file.as_str())) {
            wrong.push(format!("{file}: {got:?}, {want} wanted"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
