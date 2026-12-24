//! How many of the fixtures' markers are found on the lines Find lines reads: `cargo run --release --example line_markers`
use plottracer_core::algorithms::find_lines::ink::Box;
use plottracer_core::algorithms::find_lines::lines::{find_lines, FindLinesOptions};
use plottracer_core::algorithms::line_markers::{markers_on_lines, LinePicture};
use serde_json::Value;

fn main() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../algorithms/__tests__/fixtures/markers");
    let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "json") && p.file_name().unwrap().to_str().unwrap().starts_with("line")).collect();
    files.sort();
    for f in files {
        let t: Value = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
        let mut r = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(f.with_extension("png")).unwrap())).read_info().unwrap();
        let mut d = vec![0; r.output_buffer_size()];
        let i = r.next_frame(&mut d).unwrap();
        let (w, h) = (i.width as usize, i.height as usize);
        let rgba: Vec<u8> = if i.color_type == png::ColorType::Rgba { d } else { d.chunks(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect() };
        let b = |k: &str| { let v: Vec<f64> = t[k].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect(); Box { x0: v[0], y0: v[1], x1: v[2], y1: v[3] } };
        let masks = [b("legend")];
        let found = find_lines(&rgba, w, h, [0.0; 3], b("box"), &FindLinesOptions { masks: masks.to_vec(), ..Default::default() });
        let lines: Vec<_> = found.lines.iter().map(|l| l.points.clone()).collect();
        let on = markers_on_lines(&LinePicture { rgba: &rgba, width: w, height: h, region: b("box"), masks: &masks }, [0.0; 3], &lines);
        let all: Vec<[f64; 2]> = on.iter().flatten().copied().collect();
        let mut said = Vec::new();
        for s in t["series"].as_array().unwrap() {
            let truth: Vec<[f64; 2]> = s["markers"].as_array().unwrap().iter().map(|m| [m[0].as_f64().unwrap(), m[1].as_f64().unwrap()]).collect();
            let hit = truth.iter().filter(|m| all.iter().any(|a| (a[0] - m[0]).hypot(a[1] - m[1]) < 2.0)).count();
            said.push(format!("{}{} {hit}/{}", s["marker"].as_str().unwrap(), if s["fill"] == "none" { " open" } else { "" }, truth.len()));
        }
        let truth: Vec<[f64; 2]> = t["series"].as_array().unwrap().iter().flat_map(|s| s["markers"].as_array().unwrap()).map(|m| [m[0].as_f64().unwrap(), m[1].as_f64().unwrap()]).collect();
        let wrong = all.iter().filter(|a| !truth.iter().any(|m| (a[0] - m[0]).hypot(a[1] - m[1]) < 2.0)).count();
        println!("{:<28} width {:.1}, {} lines, on each {:?}: {}, {wrong} wrong", f.file_stem().unwrap().to_str().unwrap(), found.line_width, lines.len(), on.iter().map(Vec::len).collect::<Vec<_>>(), said.join(", "));
    }
}
