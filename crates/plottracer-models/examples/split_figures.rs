//! The plots found on each of many pictures, one line of JSON a picture:
//! `PLOTTRACER_MODELS=... split_figures LIST.txt [PART/PARTS] > out.jsonl`
use plottracer_models::reader::{ModelDirs, Reader};
use plottracer_models::{picture::Picture, runtime::{Gpu, Stop}};
use serde_json::json;
use std::time::{Duration, Instant};

fn main() {
    let mut args = std::env::args().skip(1);
    let list = std::fs::read_to_string(args.next().expect("a list of pictures")).expect("the list");
    let part = args.next().unwrap_or_else(|| "0/1".into());
    let (part, parts) = part.split_once('/').expect("PART/PARTS");
    let mut reader = Reader::new(ModelDirs::find(), Gpu::new(None));
    for file in list.lines().skip(part.parse().unwrap()).step_by(parts.parse().unwrap()) {
        let Ok(img) = image::open(file) else {
            eprintln!("not read: {file}");
            continue;
        };
        let img = img.to_rgba8();
        let Some(pic) = Picture::new(&img, img.width() as usize, img.height() as usize) else { continue };
        let t = Instant::now();
        let found = reader.find_panels(&pic, &Stop::after(Duration::from_secs(120)));
        let ms = t.elapsed().as_millis() as u64;
        println!("{}", json!({ "file": file, "ms": ms, "error": found.as_ref().err(), "plots": found.unwrap_or_default().iter().map(|b| [b.x0, b.y0, b.x1, b.y1]).collect::<Vec<_>>() }));
    }
}
