//! What the models cost in memory and time, step by step (Linux):
//! `rust/capped cargo run --release -p plottracer-models --example memory`
use plottracer_models::reader::{ModelDirs, Reader};
use plottracer_models::{picture::Picture, runtime::{Gpu, Stop}};
use std::time::{Duration, Instant};

fn held() -> f64 {
    let all = std::fs::read_to_string("/proc/self/smaps_rollup").unwrap_or_default();
    all.lines().find_map(|l| l.strip_prefix("Pss:")?.trim().strip_suffix(" kB")?.trim().parse::<f64>().ok()).unwrap_or(0.0) / 1024.0
}

fn main() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../samples/scatter-crosslink-modulus.png");
    let img = image::open(root).expect("the sample").to_rgba8();
    let pic = Picture::new(&img, img.width() as usize, img.height() as usize).expect("a picture");
    let mut reader = Reader::new(ModelDirs::find(), Gpu::new(None));
    let stop = Stop::after(Duration::from_secs(60));
    println!("{:<22}{:>7.0} MB", "start", held());
    let step = |name: &str, reader: &mut Reader, what: fn(&mut Reader, &Picture, &Stop) -> bool| {
        let t = Instant::now();
        assert!(what(reader, &pic, &stop), "{name} failed");
        println!("{name:<22}{:>7.0} MB {:>6.0} ms", held(), t.elapsed().as_secs_f64() * 1000.0);
    };
    for round in ["first", "second", "third"] {
        step(&format!("graph type, {round}"), &mut reader, |r, p, s| r.classify(&plottracer_engine::figure_type::OWN, p, s).is_ok());
        step(&format!("axes, {round}"), &mut reader, |r, p, s| r.read_picture_axes(p, s).is_ok());
    }
    drop(reader);
    println!("{:<22}{:>7.0} MB", "models let go", held());
}
