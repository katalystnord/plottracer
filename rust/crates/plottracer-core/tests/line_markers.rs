//! The markers on the lines Find lines reads, against where the figures' own program drew them
//! (`algorithms/__tests__/fixtures/markers`).

use plottracer_core::algorithms::find_lines::ink::Box;
use plottracer_core::algorithms::find_lines::lines::{find_lines, FindLinesOptions};
use plottracer_core::algorithms::line_markers::{markers_on_lines, LinePicture};
use serde_json::Value;

type Pt = [f64; 2];

fn picture(path: &str) -> (Vec<u8>, usize, usize) {
    let f = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").join(path);
    let mut d = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(f).unwrap()));
    d.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut r = d.read_info().unwrap();
    let mut rgba = vec![0; r.output_buffer_size()];
    let i = r.next_frame(&mut rgba).unwrap();
    (rgba, i.width as usize, i.height as usize)
}

/// (each line's markers, the drawn ones not behind the legend)
fn on(name: &str) -> (Vec<Vec<Pt>>, Vec<Pt>) {
    let t: Value = serde_json::from_slice(&std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../../algorithms/__tests__/fixtures/markers/{name}.json"))).unwrap()).unwrap();
    let (rgba, w, h) = picture(&format!("algorithms/__tests__/fixtures/markers/{name}.png"));
    let numbers = |v: &Value| -> Vec<f64> { v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect() };
    let box_of = |k: &str| {
        let v = numbers(&t[k]);
        Box { x0: v[0], y0: v[1], x1: v[2], y1: v[3] }
    };
    let (region, masks) = (box_of("box"), [box_of("legend")]);
    let found = find_lines(&rgba, w, h, [0.0; 3], region, &FindLinesOptions { masks: masks.to_vec(), ..Default::default() });
    let lines: Vec<_> = found.lines.into_iter().map(|l| l.points).collect();
    let got = markers_on_lines(&LinePicture { rgba: &rgba, width: w, height: h, region, masks: &masks }, [0.0; 3], &lines);
    let l = masks[0];
    let seen = |m: &Pt| !(m[0] > l.x0 && m[0] < l.x1 && m[1] > l.y0 && m[1] < l.y1);
    let drawn = t["series"].as_array().unwrap().iter().flat_map(|s| s["markers"].as_array().unwrap()).map(|m| [m[0].as_f64().unwrap(), m[1].as_f64().unwrap()]).filter(seen).collect();
    (got, drawn)
}

#[test]
fn every_marker_on_a_whole_line_is_found_and_nothing_else_is() {
    for name in ["line-gg-solid-filled3", "line-mpl-solid-filled4", "line-mpl-solid-open3"] {
        let (got, drawn) = on(name);
        let all: Vec<Pt> = got.iter().flatten().copied().collect();
        assert_eq!(all.len(), drawn.len(), "{name}");
        for m in &drawn {
            assert!(all.iter().any(|a| (a[0] - m[0]).hypot(a[1] - m[1]) < 2.0), "{name}: {m:?}");
        }
        // in the line's own order: along these, always to one side
        assert!(got.iter().all(|l| l.windows(2).all(|p| p[0][0] < p[1][0]) || l.windows(2).all(|p| p[0][0] > p[1][0])), "{name}");
    }
}

#[test]
fn markers_that_touch_are_taken_apart() {
    let (got, drawn) = on("line-mpl-solid-every");
    let circles = got.iter().map(Vec::len).max();
    assert_eq!(circles, Some(41), "the filled circles, one on every point");
    let wrong = got.iter().flatten().filter(|a| !drawn.iter().any(|m| (a[0] - m[0]).hypot(a[1] - m[1]) < 2.0)).count();
    assert!(wrong <= 1, "{wrong}");
}

/// A line drawn with sharp peaks and a crossing, and with one lone blob on it.
#[test]
fn peaks_crossings_and_a_lone_blob_are_no_markers() {
    let (w, h) = (400usize, 200usize);
    let mut d = vec![255u8; w * h * 4];
    let mut dot = |x: f64, y: f64, r: f64| {
        for yy in 0..h {
            for xx in 0..w {
                if (xx as f64 + 0.5 - x).hypot(yy as f64 + 0.5 - y) <= r {
                    d[(yy * w + xx) * 4..][..3].fill(0);
                }
            }
        }
    };
    let saw = |x: f64| 100.0 + 60.0 * (((x / 40.0) % 2.0) - 1.0).abs() * if (x / 80.0) as usize % 2 == 0 { 1.0 } else { 0.4 };
    let line: Vec<Pt> = (20..380).map(|x| [f64::from(x), saw(f64::from(x))]).collect();
    let other: Vec<Pt> = (20..380).map(|x| [f64::from(x), 60.0 + f64::from(x) / 4.0]).collect();
    for p in line.iter().chain(&other) {
        dot(p[0], p[1], 1.2);
    }
    dot(200.0, 110.0, 6.0);
    let p = LinePicture { rgba: &d, width: w, height: h, region: Box { x0: 0.0, y0: 0.0, x1: w as f64, y1: h as f64 }, masks: &[] };
    assert_eq!(markers_on_lines(&p, [0.0; 3], &[line, other]), vec![Vec::<Pt>::new(), Vec::new()]);
}

/// The markers read on one line drawn with this pen, with a square this wide at each of these places along it. A
/// thinner line of the same ink runs below it.
fn squares_on(line: &[Pt], pen: f64, width: f64, places: &[usize]) -> usize {
    let (w, h) = (400usize, 200usize);
    let mut d = vec![255u8; w * h * 4];
    let mut fill = |x: f64, y: f64, half: f64| {
        for yy in (y - half).round() as usize..(y + half).round() as usize {
            for xx in (x - half).round() as usize..(x + half).round() as usize {
                d[(yy * w + xx) * 4..][..3].fill(0);
            }
        }
    };
    let thin: Vec<Pt> = (20..=380).map(|x| [f64::from(x), 180.0]).collect();
    thin.iter().for_each(|p| fill(p[0], p[1], 1.0));
    line.windows(2).for_each(|s| (0..20).for_each(|t| fill(s[0][0] + (s[1][0] - s[0][0]) * f64::from(t) / 20.0, s[0][1] + (s[1][1] - s[0][1]) * f64::from(t) / 20.0, pen / 2.0)));
    places.iter().for_each(|&i| fill(line[i][0], line[i][1], width / 2.0));
    let p = LinePicture { rgba: &d, width: w, height: h, region: Box { x0: 0.0, y0: 0.0, x1: w as f64, y1: h as f64 }, masks: &[] };
    markers_on_lines(&p, [0.0; 3], &[line.to_vec(), thin])[0].len()
}

/// What published line charts have on their lines that is no marker: thick spots, blobs inside a line, blobs on a
/// curve that goes its own way between them.
#[test]
fn a_line_runs_straight_through_markers_clearly_wider_than_itself() {
    let level: Vec<Pt> = (20..=380).map(|x| [f64::from(x), 100.0]).collect();
    let all = [0, 60, 120, 180, 240, 300, 360];
    assert_eq!(squares_on(&level, 5.0, 14.0, &all), 7);
    assert_eq!(squares_on(&level, 5.0, 10.0, &all), 0, "thick spots");
    assert_eq!(squares_on(&level, 5.0, 14.0, &[60, 120, 180, 240, 300]), 0, "none at either end");
    let waves: Vec<Pt> = (20..=380).map(|x| [f64::from(x), 100.0 + 40.0 * (f64::from(x - 20) / 60.0 * std::f64::consts::TAU).sin()]).collect();
    assert_eq!(squares_on(&waves, 3.0, 11.0, &all), 0, "a curve of its own between them");
}
