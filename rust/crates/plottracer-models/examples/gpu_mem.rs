//! What the chart-element model costs in memory on the card: `gpu_mem`. Reads /proc, so on Linux only.
#[cfg(not(target_os = "linux"))]
fn main() {}

#[cfg(target_os = "linux")]
fn main() {
    linux::main();
}

#[cfg(target_os = "linux")]
mod linux {
    use plottracer_models::{
        figdet,
        picture::Picture,
        reader::ModelDirs,
        runtime::{Gpu, Model, Place, Stop},
    };
    use std::time::{Duration, Instant};
    fn mb() -> u64 {
        let s = std::fs::read_to_string("/proc/self/smaps_rollup").unwrap();
        s.lines()
            .find_map(|l| l.strip_prefix("Private_Dirty:"))
            .unwrap()
            .split_whitespace()
            .next()
            .unwrap()
            .parse::<u64>()
            .unwrap()
            / 1024
    }
    pub fn main() {
        let state = std::env::temp_dir().join(format!("plottracer-mem-{}", std::process::id()));
        let i = image::open("../samples/bar-grouped-viability.png")
            .unwrap()
            .to_rgba8();
        let p = Picture::new(&i, i.width() as usize, i.height() as usize).unwrap();
        let (gpu, stop) = (Gpu::new(Some(&state)), Stop::after(Duration::from_secs(60)));
        print!("start {} ", mb());
        let mut m = Model::load(
            &ModelDirs::find().figdet.join("detector.onnx"),
            Place::Measured,
            &gpu,
            &stop,
        )
        .unwrap();
        print!("loaded {} ", mb());
        figdet::detect(&mut m, &p, &stop).unwrap();
        print!("cpu read {} ", mb());
        m.try_gpu(Duration::from_secs(60));
        print!("card {} {} ", m.on_gpu(), mb());
        let t = Instant::now();
        for _ in 0..10 {
            figdet::detect(&mut m, &p, &stop).unwrap();
        }
        println!(
            "after ten {} MB, {} ms each",
            mb(),
            t.elapsed().as_millis() / 10
        );
        extern "C" {
            fn malloc_trim(pad: usize) -> i32;
        }
        let t = Instant::now();
        unsafe { malloc_trim(0) };
        println!("in {:.1} ms", t.elapsed().as_secs_f64() * 1000.0);
        println!("trimmed {} MB", mb());
        drop(m);
        unsafe { malloc_trim(0) };
        println!("without the model {} MB", mb());
        let _ = std::fs::remove_dir_all(&state);
    }
}
