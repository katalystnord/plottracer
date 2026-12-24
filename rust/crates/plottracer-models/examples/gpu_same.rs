//! Whether the card's answers are the CPU's: the chart-element model's raw outputs and its elements, both ways, over
//! a list of figures. `gpu_same LIST STEP`
use plottracer_models::picture::Picture;
use plottracer_models::reader::ModelDirs;
use plottracer_models::runtime::{Gpu, Model, Place, Stop};
use plottracer_models::figdet;
use std::time::Duration;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let list = std::fs::read_to_string(&a[0]).unwrap();
    let state = std::env::temp_dir().join(format!("plottracer-same-{}", std::process::id()));
    std::fs::create_dir_all(&state).unwrap();
    let stop = Stop::after(Duration::from_secs(60));
    let gpu = Gpu::new(Some(&state));
    let path = ModelDirs::find().figdet.join("detector.onnx");
    let mut cpu = Model::load(&path, Place::Cpu, &gpu, &stop).unwrap();
    let mut card = Model::load(&path, Place::Measured, &gpu, &stop).unwrap();
    let (mut n, mut differ, mut far) = (0, 0, Vec::new());
    for f in list.lines().step_by(a[1].parse().unwrap()) {
        let Ok(i) = image::open(f) else { continue };
        let i = i.to_rgba8();
        let p = Picture::new(&i, i.width() as usize, i.height() as usize).unwrap();
        if n == 0 {
            figdet::detect(&mut card, &p, &stop).unwrap();
            card.try_gpu(Duration::from_secs(60));
            println!("on the card: {}", card.on_gpu());
        }
        n += 1;
        let keep = |v: Vec<plottracer_engine::picture_axes::Detection>| v.into_iter().filter(|d| d.score >= 0.3).collect::<Vec<_>>();
        let (x, y) = (keep(figdet::detect(&mut cpu, &p, &stop).unwrap()), keep(figdet::detect(&mut card, &p, &stop).unwrap()));
        let mut worst: f64 = 0.0;
        let mut missing = 0;
        for d in &x {
            let near = y.iter().filter(|e| e.cls == d.cls).map(|e| {
                [d.r#box.x0 - e.r#box.x0, d.r#box.y0 - e.r#box.y0, d.r#box.x1 - e.r#box.x1, d.r#box.y1 - e.r#box.y1].iter().fold(0.0f64, |m, v| m.max(v.abs()))
            }).fold(f64::INFINITY, f64::min);
            if near > 2.0 { missing += 1 } else { worst = worst.max(near) }
        }
        if missing > 0 || x.len() != y.len() {
            differ += 1;
            println!("{} against {} elements, {missing} unmatched: {f}", x.len(), y.len());
        }
        far.push(worst);
    }
    far.sort_by(f64::total_cmp);
    println!("{n} figures, {differ} with other elements; matched boxes at most {:.4} px apart in half of the figures, {:.3} px in the worst", far[far.len() / 2], far[far.len() - 1]);
    let _ = std::fs::remove_dir_all(&state);
}
