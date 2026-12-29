use plottracer_core::algorithms::{sample_pixel::PixelSource, triangle::find_triangle};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    for f in std::fs::read_to_string(&a[1]).unwrap().lines() {
        let img = image::ImageReader::open(f).unwrap().with_guessed_format().unwrap().decode().unwrap().to_rgba8();
        let t0 = std::time::Instant::now();
        let t = find_triangle(&PixelSource { data: &img, width: img.width() as usize, height: img.height() as usize });
        if let (Some(t), Some(o)) = (&t, a.get(2)) {
            let mut b = img.to_vec();
            plottracer_core::algorithms::triangle::without_its_lines(&mut b, img.width() as usize, img.height() as usize, &[t.left, t.right, t.tip]);
            image::save_buffer(format!("{o}/{}.png", std::path::Path::new(f).file_stem().unwrap().to_string_lossy()), &b, img.width(), img.height(), image::ColorType::Rgba8).unwrap();
        }
        println!("{}", serde_json::json!({"f": f, "t": t, "ms": t0.elapsed().as_millis() as u64}));
    }
}
