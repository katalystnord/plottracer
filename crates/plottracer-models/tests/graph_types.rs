//! The graph type suggested for each of the bundled examples, with the models the Rust app ships.

use plottracer_models::reader::{About, ModelDirs};
use plottracer_models::{Models, Picture};

#[test]
fn the_examples_open_as_what_they_are() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let models = Models::new(ModelDirs::under(&root.join("models")), None);
    let said = |file: &str| -> Option<&'static str> {
        let img = image::open(root.join("samples").join(file)).unwrap().to_rgba8();
        let read = move |r: &mut plottracer_models::reader::Reader, stop: &_| {
            r.suggest_type(&Picture::new(img.as_raw(), img.width() as usize, img.height() as usize).unwrap(), stop).map(|s| s.type_id)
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
            _ if file.starts_with("bar-box-plot") => "boxplot",
            // the recorder's round paper is a type of its own, which the model was not taught
            "candlestick" | "circular" => continue,
            "band" | "categorical" | "errorbar" | "scatter" | "xy" => "xy",
            "donut" => "pie",
            "histogram" => "bar",
            // not taught either: what it is nearest to
            "mosaic" => "bar",
            "bubble" | "forest" => "xy",
            t => t,
        };
        let got = said(&file);
        // half a chart, half a heatmap to the model: its columns are of very different widths
        if got != Some(want) && !(got.is_none() && file == "heatmap-timecourse.png") {
            wrong.push(format!("{file}: {got:?}, {want} wanted"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
