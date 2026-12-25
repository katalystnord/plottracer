//! What a graphics card gains: the models that may use one, on the CPU and on the card, over the same figures.
//! `rust/capped cargo run --release -p plottracer-models --features gpu --example gpu`
//! `VK_DRIVER_FILES=/usr/share/vulkan/icd.d/nvidia_icd.json` (or `intel_icd.json`, `lvp_icd.json`) picks the card.
use plottracer_models::reader::ModelDirs;
use plottracer_models::runtime::{Gpu, Model, Place, Stop};
use plottracer_models::{figdet, figtype, picture::Picture};
use std::time::{Duration, Instant};

const FIGURES: [&str; 4] = ["scatter-crosslink-modulus", "bar-grouped-viability", "contour-potential-energy", "errorbar-failure-time-asymmetric"];
const ROUNDS: usize = 4;

/// Every answer of one read as plain numbers, and what the read is of.
type Read = fn(&mut [Model], &Picture, &Stop) -> Vec<f64>;

fn elements(m: &mut [Model], p: &Picture, stop: &Stop) -> Vec<f64> {
    let found = figdet::detect(&mut m[0], p, stop).expect("the elements");
    found.iter().filter(|d| d.score >= 0.3).flat_map(|d| [d.r#box.x0, d.r#box.y0, d.r#box.x1, d.r#box.y1]).collect()
}

fn graph_type(m: &mut [Model], p: &Picture, stop: &Stop) -> Vec<f64> {
    let [own, docling] = m else { panic!("two models") };
    let (a, b) = figtype::classify(plottracer_engine::figure_type::OWN.side, own, docling, p, stop).expect("the graph type");
    a.into_iter().chain(b).collect()
}

/// The middle time of a read, in ms, and each figure's answer.
fn timed(read: Read, m: &mut [Model], figures: &[(Vec<u8>, usize, usize)], stop: &Stop) -> (f64, Vec<Vec<f64>>) {
    let (mut t, mut out) = (Vec::new(), Vec::new());
    for _ in 0..ROUNDS {
        out.clear();
        for (data, w, h) in figures {
            let p = Picture::new(data, *w, *h).expect("a picture");
            let at = Instant::now();
            out.push(read(m, &p, stop));
            t.push(at.elapsed().as_secs_f64() * 1000.0);
        }
    }
    t.sort_by(f64::total_cmp);
    (t[t.len() / 2], out)
}

fn main() {
    let samples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../samples");
    let figures: Vec<_> = FIGURES
        .iter()
        .filter_map(|f| image::open(samples.join(format!("{f}.png"))).ok())
        .map(|i| i.to_rgba8())
        .map(|i| (i.width() as usize, i.height() as usize, i.into_raw()))
        .map(|(w, h, d)| (d, w, h))
        .collect();
    let dirs = ModelDirs::find();
    let state = std::env::temp_dir().join(format!("plottracer-gpu-{}", std::process::id()));
    std::fs::create_dir_all(&state).expect("a folder for the marker");
    let stop = Stop::after(Duration::from_secs(120));
    println!("{} figures, {ROUNDS} rounds", figures.len());
    let sets: [(&str, Vec<std::path::PathBuf>, Read); 2] =
        [("chart elements", vec![dirs.figdet.join("detector.onnx")], elements), ("graph type", vec![dirs.figtype.join("own.onnx"), dirs.figtype.join("docling.onnx")], graph_type)];
    for (name, paths, read) in sets {
        let gpu = Gpu::new(Some(&state));
        let load = |place| -> Vec<Model> { paths.iter().map(|p| Model::load(p, place, &gpu, &stop).expect("the model")).collect() };
        let (cpu_ms, a) = timed(read, &mut load(Place::Cpu), &figures, &stop);
        let mut card = load(Place::Measured);
        timed(read, &mut card, &figures[..1], &stop);
        let at = Instant::now();
        card.iter_mut().for_each(|m| m.try_gpu(Duration::from_secs(60)));
        let trial = at.elapsed().as_secs_f64();
        let on = card.iter().filter(|m| m.on_gpu()).count();
        if on == 0 {
            println!("{name:<16} CPU {cpu_ms:>6.0} ms   stays on the CPU (trial {trial:.1} s)");
            continue;
        }
        let (card_ms, b) = timed(read, &mut card, &figures, &stop);
        let same = a.iter().zip(&b).all(|(x, y)| x.len() == y.len());
        let apart = a.iter().flatten().zip(b.iter().flatten()).map(|(x, y)| (x - y).abs()).fold(0.0, f64::max);
        println!(
            "{name:<16} CPU {cpu_ms:>6.0} ms   card {card_ms:>6.0} ms ({on} of {} models)   {:.1} times as fast   trial {trial:.1} s   same count {same}, largest difference {apart:.1e}",
            card.len(),
            cpu_ms / card_ms
        );
    }
    let _ = std::fs::remove_dir_all(&state);
}
