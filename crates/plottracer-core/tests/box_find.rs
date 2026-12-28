//! The boxes of a box plot, found on a picture. Cases: `docs/v3.5-boxes-cases.md`.

use plottracer_core::algorithms::box_find::{find_boxes, FoundBox};
use plottracer_core::algorithms::sample_pixel::PixelSource;
use serde_json::Value;

fn png(path: &std::path::Path) -> (Vec<u8>, usize, usize) {
    let mut d = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap()));
    d.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut r = d.read_info().unwrap();
    let mut data = vec![0; r.output_buffer_size()];
    let i = r.next_frame(&mut data).unwrap();
    (data, i.width as usize, i.height as usize)
}

/// How well many figures are read whose marks are known: `BOXES` names a folder with `boxes.json` and the pictures.
///   BOXES=DIR cargo test --release -p plottracer-core --test box_find many -- --ignored --nocapture
#[test]
#[ignore]
fn many_figures() {
    let dir = std::path::PathBuf::from(std::env::var("BOXES").unwrap());
    let all: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("boxes.json")).unwrap()).unwrap();
    let (mut boxes, mut found, mut extra, mut whole) = (0, 0, 0, 0);
    let (mut seen, mut right) = ([0; 5], [0; 5]);
    for (name, f) in all.as_object().unwrap() {
        let (data, width, height) = png(&dir.join(format!("{name}.png")));
        let n = |v: &Value| v.as_f64().unwrap();
        let p = &f["plot"];
        let lying = f["lying"].as_bool().unwrap_or(false);
        let mut got: Vec<Option<FoundBox>> =
            find_boxes(&PixelSource { data: &data, width, height }, (n(&p["x0"]), n(&p["y0"]), n(&p["width"]), n(&p["height"])), lying).into_iter().map(Some).collect();
        let true_boxes = f["boxes"].as_array().unwrap();
        if std::env::var("EACH").is_ok() {
            let all: Vec<Value> = got.iter().flatten().map(|b| serde_json::json!([b.across.0, b.across.1, b.marks])).collect();
            println!("EACH\t{name}\t{lying}\t{}", Value::from(all));
        }
        let (mut here, mut said) = (0, Vec::new());
        for t in true_boxes {
            boxes += 1;
            // the marks the other way round where the figure's values fall down the picture
            let mut marks: Vec<Option<f64>> = t["marks"].as_array().unwrap().iter().map(Value::as_f64).collect();
            if marks[4] < marks[0] {
                marks.reverse();
            }
            let x = n(&t["x"]);
            let hit = got.iter_mut().find(|g| {
                g.as_ref().is_some_and(|g| {
                    let mid = (g.across.0 + g.across.1) / 2.0;
                    let over = g.marks[1].zip(marks[3]).is_none_or(|(a, b)| a < b + 4.0) && g.marks[3].zip(marks[1]).is_none_or(|(a, b)| a > b - 4.0);
                    (mid - x).abs() < 5.0_f64.max(0.3 * n(&t["w"])) && over
                })
            });
            let Some(g) = hit.and_then(Option::take) else {
                said.push(format!("x {x:.0}: none"));
                continue;
            };
            found += 1;
            here += 1;
            let mut good = true;
            for k in 0..5 {
                if let (Some(a), Some(b)) = (g.marks[k], marks[k]) {
                    seen[k] += 1;
                    if (a - b).abs() <= 3.0 {
                        right[k] += 1;
                    } else {
                        good = false;
                        said.push(format!("x {x:.0} {}: {a:.0} for {b:.0}", ["whisker a", "edge a", "median", "edge b", "whisker b"][k]));
                    }
                } else {
                    good = false;
                }
            }
            whole += usize::from(good);
        }
        let more = got.iter().flatten().count();
        extra += more;
        if !said.is_empty() || more > 0 {
            println!("{name}: {here} of {}, {more} that are none; {}", true_boxes.len(), said.join("; "));
        }
    }
    println!("{boxes} boxes, {found} found, {whole} with all five marks within 3 px; {extra} found that are none");
    println!("within 3 px, of those found: {:?} of {:?}", right, seen);
}
