//! `docs/v3.4-bands-cases.md`: the edges of a band around a line, against where matplotlib put them.
mod common;
use common::{read_png, repo_root};
use plottracer_core::algorithms::band_find::{find_band, find_band_among, Band, OnLine};
use plottracer_core::algorithms::error_bar_find::{ErrorEnd, Point2D, RasterImage};
use serde_json::Value;

fn points(v: &Value) -> Vec<[f64; 2]> {
    v.as_array().unwrap().iter().map(|p| [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()]).collect()
}

fn figure(name: &str) -> Value {
    let all: Value = serde_json::from_str(&std::fs::read_to_string(repo_root().join("fixtures/bands/bands.json")).unwrap()).unwrap();
    all[name].clone()
}

fn ink(s: &Value) -> [f64; 3] {
    [0, 1, 2].map(|i| s["color"][i].as_f64().unwrap())
}

/// The colors of the other lines on the figure.
fn others(f: &Value, but: &str) -> Vec<[f64; 3]> {
    f["series"].as_object().unwrap().iter().filter(|o| o.0 != but).map(|o| ink(o.1)).collect()
}

fn read(name: &str, series: &str) -> (Option<Band>, Value) {
    let f = figure(name);
    let s = f["series"][series].clone();
    let img = read_png(&format!("fixtures/bands/{name}.png"));
    let line: Vec<OnLine> = points(&s["line"]).iter().map(|p| OnLine {
        at: Point2D { x: p[0], y: p[1] },
        along: Point2D { x: 0.0, y: -1.0 },
        reach: [p[1], img.height as f64 - p[1]],
    }).collect();
    (find_band_among(&RasterImage { data: &img.data, width: img.width, height: img.height }, &line, Some(ink(&s)), &others(&f, series)), s)
}

/// How far each edge is from where it was drawn, px; None where none was found.
fn off(edges: &[[ErrorEnd; 2]], truth: &Value) -> Vec<Option<f64>> {
    let (low, high) = (points(&truth[0]), points(&truth[1]));
    edges.iter().zip(low.iter().zip(&high)).flat_map(|(e, (lo, hi))| [(e[0], hi[1]), (e[1], lo[1])]).map(|(e, y)| match e {
        ErrorEnd::Found { end, .. } => Some(end.y - y),
        ErrorEnd::Absent { .. } => None,
    }).collect()
}

fn check(name: &str, series: &str, least: f64) {
    let (band, truth) = read(name, series);
    let band = band.unwrap_or_else(|| panic!("{name} {series}: no band"));
    println!("{name} {series}: tint {:?} on {:?}", band.tint, band.paper);
    let off = off(&band.edges, &truth["bands"][0]);
    let good = off.iter().flatten().filter(|d| d.abs() <= 2.0).count();
    let wrong: Vec<_> = off.iter().enumerate().filter(|(_, d)| d.is_some_and(|d| d.abs() > 2.0)).collect();
    // an edge right under a grid line or another line is known no better than that line is thick
    assert!(wrong.len() * 20 <= off.len() && wrong.iter().all(|(_, d)| d.is_some_and(|d| d.abs() <= 4.0)), "{name} {series}: {wrong:?} of {off:?}");
    assert!(good as f64 >= least * off.len() as f64, "{name} {series}: {good} of {}: {off:?}", off.len());
}

#[test]
fn both_edges_of_a_band_are_found_over_a_grid() {
    check("one", "A", 0.95);
}
#[test]
fn bands_lying_over_each_other_are_told_apart() {
    check("two", "A", 0.9);
    check("two", "B", 0.9);
}
#[test]
fn three_bands_that_hardly_lie_alone_anywhere_are_told_apart() {
    for name in ["A", "B", "C"] {
        check("three", name, 0.9);
    }
}
#[test]
fn a_gray_band_on_a_gray_panel_is_not_the_panel() {
    check("gray", "A", 0.95);
}
#[test]
fn an_edge_drawn_as_a_line_is_the_middle_of_it() {
    check("outlined", "A", 1.0);
}
#[test]
fn an_edge_crossing_a_grid_line_keeps_its_course() {
    let (w, h) = (400usize, 300usize);
    let (ink, tint, paper) = ([30.0, 80.0, 130.0], 0.22, 255.0);
    // edges sloping gently, and grid lines 1 and 2 px thick that they cross
    let (top, bottom) = (|x: f64| 60.0 + 0.09 * x, |x: f64| 190.0 + 0.12 * x);
    let mut data = vec![255u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let grid = [75, 76, 215].contains(&y) || x == 200;
            let under = if grid { 216.0 } else { paper };
            let (t, b) = (top(x as f64), bottom(x as f64));
            let covered = ((y as f64 + 1.0).min(b) - (y as f64).max(t)).clamp(0.0, 1.0);
            let on_line = (y as f64 - 130.0).abs() <= 1.0;
            for c in 0..3 {
                let v = under + (ink[c] - under) * tint * covered;
                data[(y * w + x) * 4 + c] = if on_line { ink[c] } else { v }.round() as u8;
            }
        }
    }
    let line: Vec<OnLine> = (5..395).step_by(3).map(|x| OnLine { at: Point2D { x: x as f64, y: 130.0 }, along: Point2D { x: 0.0, y: -1.0 }, reach: [129.0, 168.0] }).collect();
    let band = find_band(&RasterImage { data: &data, width: w, height: h }, &line, Some(ink)).unwrap();
    let mut far = Vec::new();
    for (p, e) in line.iter().zip(&band.edges) {
        for (e, y) in [(e[0], top(p.at.x)), (e[1], bottom(p.at.x))] {
            match e {
                ErrorEnd::Found { end, .. } if (end.y - y).abs() <= 0.5 => {}
                ErrorEnd::Found { end, .. } => far.push((p.at.x, end.y - y)),
                _ => far.push((p.at.x, f64::NAN)),
            }
        }
    }
    assert!(far.is_empty(), "{far:?}");
}
#[test]
fn a_compressed_picture_is_read_all_the_same() {
    check("soft", "A", 0.95);
}
#[test]
fn a_band_in_a_wider_one_gives_both() {
    check("nested", "A", 0.95);
    let (band, truth) = read("nested", "A");
    let off = off(&band.unwrap().outer.expect("the wider band"), &truth["bands"][1]);
    assert!(off.iter().flatten().all(|d| d.abs() <= 2.0) && off.iter().flatten().count() * 10 >= off.len() * 9, "{off:?}");
}
#[test]
fn where_the_frame_cuts_a_band_off_no_edge_is_given() {
    let (band, truth) = read("cut", "A");
    let band = band.unwrap();
    let off = off(&band.edges, &truth["bands"][0]);
    let (low, high) = (points(&truth["bands"][0][0]), points(&truth["bands"][0][1]));
    // the frame of a 6.4 x 4.4 figure at 110 dpi, matplotlib's own margins
    let (top, bottom) = (0.12 * 484.0, 0.89 * 484.0);
    for (i, (lo, hi)) in low.iter().zip(&high).enumerate() {
        for (k, inside) in [(0, hi[1] > top + 1.0), (1, lo[1] < bottom - 1.0)] {
            match off[2 * i + k] {
                Some(d) => assert!(inside && d.abs() <= 2.0, "point {i} side {k}: off by {d}, inside: {inside}"),
                None => assert!(!inside, "point {i} side {k} is drawn and was not found"),
            }
        }
    }
}
#[test]
fn what_is_not_a_band_around_the_line_is_not_read_as_one() {
    for name in ["area", "bars", "part", "crossing"] {
        let (band, _) = read(name, "A");
        assert!(band.is_none(), "{name}: {:?}", band.map(|b| (b.tint, b.edges)));
    }
    check("crossing", "B", 0.9);
}

/// `BANDS=folder` made by `fixtures/bands/many.py`: how many edges are found, how many are off, in many styles.
#[test]
#[ignore]
fn many_figures() {
    let dir = std::path::PathBuf::from(std::env::var("BANDS").unwrap());
    let all: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("bands.json")).unwrap()).unwrap();
    let (mut edges, mut found, mut wrong, mut missed) = (0, 0, 0, 0);
    let mut more_than_one = 0;
    for (name, f) in all.as_object().unwrap() {
        let mut d = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(dir.join(format!("{name}.png"))).unwrap()));
        d.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
        let mut r = d.read_info().unwrap();
        let mut data = vec![0; r.output_buffer_size()];
        let i = r.next_frame(&mut data).unwrap();
        let (width, height) = (i.width as usize, i.height as usize);
        for (n, s) in f["series"].as_object().unwrap() {
            let line: Vec<OnLine> = points(&s["line"]).iter().map(|p| OnLine { at: Point2D { x: p[0], y: p[1] }, along: Point2D { x: 0.0, y: -1.0 }, reach: [p[1], height as f64 - p[1]] }).collect();
            let Some(b) = find_band_among(&RasterImage { data: &data, width, height }, &line, Some(ink(s)), &others(f, n)) else {
                missed += 1;
                println!("{name} {n}: none ({})", f["style"]);
                continue;
            };
            let off = off(&b.edges, &s["bands"][0]);
            if std::env::var("EACH").is_ok() {
                let all = off.iter().map(|d| d.map_or("x".into(), |d| format!("{d:.0}"))).collect::<Vec<_>>();
                println!("EACH\t{name}\t{n}\t{}\t{}", f["style"], all.join(" "));
            }
            let bad = off.iter().flatten().filter(|d| d.abs() > 3.0).count();
            let got = off.iter().flatten().count();
            more_than_one += off.iter().flatten().filter(|d| d.abs() > 1.0).count();
            edges += off.len();
            found += got;
            wrong += bad;
            if bad * 20 > off.len() || got * 10 < off.len() * 9 {
                println!("{name} {n}: {got} of {}, {bad} off ({})", off.len(), f["style"]);
            }
        }
    }
    println!("{edges} edges, {found} found, {wrong} more than 3 px off, {more_than_one} more than 1; {missed} bands not seen");
}
