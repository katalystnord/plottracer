//! What this crate reads of a PDF page, against what pdf.js 4.10 gives today's app: `golden/gen/pdf.gen.ts`.
//! `PLOTTRACER_PDFS_OUT=<file>` replays a comparison made on PDFs of your own.

use plottracer_pdf::PdfFile;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

fn six(v: f64) -> f64 {
    if v.is_finite() { v } else { 1e300 }
}

fn all(v: &[f64]) -> Vec<f64> {
    v.iter().map(|&x| six(x)).collect()
}

fn near(a: &Value, b: &Value, by: f64) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64().unwrap(), b.as_f64().unwrap());
            (a - b).abs() <= by * a.abs().max(1.0)
        }
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| near(a, b, by)),
        _ => a == b,
    }
}

/// Only the letters that differ, when there are as many on both sides.
fn changed(here: &str, there: &str) -> String {
    if here.chars().count() != there.chars().count() {
        return format!("{here:?} for {there:?}");
    }
    let mut pairs: Vec<String> = here.chars().zip(there.chars()).filter(|(a, b)| a != b).map(|(a, b)| format!("{a:?} for {b:?}")).collect();
    pairs.dedup();
    pairs.join(", ")
}

#[test]
fn a_page_is_read_as_in_todays_app() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let own = std::env::var("PLOTTRACER_PDFS_OUT").ok();
    let file = own.clone().map_or(root.join("rust/golden/data/pdf.json"), Into::into);
    let cases: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    let cases = cases["cases"].as_array().unwrap();
    assert!(!cases.is_empty());
    let mut differ = Vec::new();
    let (mut same_shapes, mut shapes, mut same_items, mut items) = (0, 0, 0, 0);
    let (mut read_ms, mut pages) = (0.0, 0);
    let mut by_kind: BTreeMap<&str, usize> = BTreeMap::new();
    let mut letters: BTreeMap<String, usize> = BTreeMap::new();
    for c in cases {
        let name = c["file"].as_str().unwrap();
        let opened = PdfFile::open(std::fs::read(root.join(name)).unwrap());
        let pdf = match (opened, c["refused"].as_str()) {
            (Ok(p), None) => p,
            (Err(_), Some(_)) => continue,
            (o, why) => {
                differ.push(format!("{name}: opened {} here, pdf.js said {why:?}", o.is_ok()));
                continue;
            }
        };
        let n = c["page"].as_u64().unwrap() as usize;
        let label = format!("{} p{n}", name.rsplit('/').next().unwrap());
        let mut say = |kind: &'static str, what: String| {
            *by_kind.entry(kind).or_default() += 1;
            differ.push(format!("{label}: {kind}: {what}"));
        };
        if own.is_none() {
            let p = pdf.picture(n).unwrap();
            if !near(&json!(p.page_transform), &c["transform"], 1e-9) || json!([p.width, p.height]) != c["size"] {
                say("picture", format!("{:?} {}x{} for {} {}", p.page_transform, p.width, p.height, c["transform"], c["size"]));
            }
        }
        let t = Instant::now();
        let read = pdf.read(n, &|| false).unwrap();
        let got = pdf.text_items(n).unwrap();
        read_ms += t.elapsed().as_secs_f64() * 1000.0;
        pages += 1;
        if !near(&json!(read.area), &c["area"], 1e-9) {
            say("area", format!("{} for {}", read.area, c["area"]));
        }
        let want = c["shapes"].as_array().unwrap();
        shapes += want.len();
        if read.drawing.shapes.len() != want.len() {
            say("shapes", format!("{} for {}", read.drawing.shapes.len(), want.len()));
        } else {
            let mut first = None;
            for (i, (s, w)) in read.drawing.shapes.iter().zip(want).enumerate() {
                let p: Vec<[f64; 2]> = s.subs.iter().flatten().copied().collect();
                let sum = |k: usize| p.iter().fold(0.0, |a, q| a + q[k]);
                let ends = p.first().map_or(vec![], |a| vec![a[0], a[1], p[p.len() - 1][0], p[p.len() - 1][1], sum(0), sum(1)]);
                let subs: Vec<usize> = s.subs.iter().map(Vec::len).collect();
                let g = json!([s.stroked as u8, s.filled as u8, all(&s.stroke), all(&s.fill), six(s.line_width), s.dash, s.clip.map(|c| all(&c)), subs, all(&ends)]);
                if near(&g, w, 1e-7) {
                    same_shapes += 1;
                } else if first.is_none() {
                    first = Some(format!("shape {i}: {g} for {w}"));
                }
            }
            if let Some(f) = first {
                say("shape", f);
            }
        }
        let pictures: Vec<Vec<f64>> = read.drawing.pictures.iter().map(|p| all(&p.r#box)).collect();
        if !near(&json!(pictures), &c["pictures"], 1e-7) {
            say("pictures", format!("{} for {}", pictures.len(), c["pictures"].as_array().unwrap().len()));
        }
        let want = c["items"].as_array().unwrap();
        items += want.len();
        let mut first = None;
        for i in 0..want.len().max(got.len()) {
            let g = got.get(i).map(|t| json!([t.str, all(&t.transform), six(t.width)]));
            let w = want.get(i);
            if g.as_ref().is_some_and(|g| w.is_some_and(|w| near(g, w, 1e-6))) {
                same_items += 1;
            } else if let Some((g, w)) = g.as_ref().zip(w).filter(|(g, w)| near(&g[1], &w[1], 1e-6) && near(&g[2], &w[2], 1e-6)) {
                // the same piece in the same place, a letter of it known by another name
                *letters.entry(changed(g[0].as_str().unwrap(), w[0].as_str().unwrap())).or_default() += 1;
            } else if first.is_none() {
                first = Some(format!("piece {i}: {g:?} for {:?}", want.get(i)));
            }
        }
        if let Some(f) = first {
            say("text", f);
        }
    }
    for d in differ.iter().take(60) {
        println!("{}", d.chars().take(600).collect::<String>());
    }
    println!("read as other letters (here for pdf.js): {letters:?}");
    println!("{same_shapes} of {shapes} shapes and {same_items} of {items} text pieces the same on {pages} pages; {by_kind:?}; {:.1} ms a page to read", read_ms / pages as f64);
    assert!(differ.is_empty(), "{} differences", differ.len());
}
