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

// ---------------------------------------------------------------- the cases, each on a figure drawn here

const WHITE: [u8; 3] = [255; 3];
const BLACK: [u8; 3] = [0; 3];

struct Figure {
    rgba: Vec<u8>,
    w: usize,
    h: usize,
}

impl Figure {
    fn new(ground: [u8; 3]) -> Figure {
        let (w, h) = (420, 320);
        Figure { rgba: (0..w * h).flat_map(|_| [ground[0], ground[1], ground[2], 255]).collect(), w, h }
    }

    fn block(&mut self, x: (usize, usize), y: (usize, usize), c: [u8; 3]) {
        for v in y.0..y.1 {
            for u in x.0..x.1 {
                self.rgba[(v * self.w + u) * 4..][..3].copy_from_slice(&c);
            }
        }
    }

    /// A box 50 wide round `x` with its line two thick, each mark's middle at the height given: whisker, edge, median,
    /// edge, whisker.
    fn boxed(&mut self, x: usize, m: [usize; 5], fill: [u8; 3], line: [u8; 3], cap: bool, dash: usize) {
        for v in (m[0]..m[1]).chain(m[3]..m[4]) {
            let from = if v < m[1] { m[1] - v } else { v - m[3] };
            if dash == 0 || from / dash % 2 == 0 {
                self.block((x - 1, x + 1), (v, v + 1), line);
            }
        }
        if cap {
            self.block((x - 12, x + 12), (m[0] - 1, m[0] + 1), line);
            self.block((x - 12, x + 12), (m[4] - 1, m[4] + 1), line);
        }
        self.block((x - 25, x + 25), (m[1] - 1, m[3] + 1), line);
        self.block((x - 23, x + 23), (m[1] + 1, m[3] - 1), fill);
        self.block((x - 25, x + 25), (m[2] - 1, m[2] + 1), line);
    }

    fn found(&self) -> Vec<FoundBox> {
        find_boxes(&PixelSource { data: &self.rgba, width: self.w, height: self.h }, (0.0, 0.0, self.w as f64, self.h as f64), false)
    }

    /// The figure on its side, read as one whose boxes lie down.
    fn found_lying(&self) -> Vec<FoundBox> {
        let mut data = vec![0; self.rgba.len()];
        for y in 0..self.h {
            for x in 0..self.w {
                let (from, to) = ((y * self.w + x) * 4, (x * self.h + y) * 4);
                data[to..to + 4].copy_from_slice(&self.rgba[from..from + 4]);
            }
        }
        find_boxes(&PixelSource { data: &data, width: self.h, height: self.w }, (0.0, 0.0, self.h as f64, self.w as f64), true)
    }
}

fn are(found: &[FoundBox], want: &[[usize; 5]]) {
    assert_eq!(found.len(), want.len(), "{found:#?}");
    for (b, want) in found.iter().zip(want) {
        for (got, want) in b.marks.iter().zip(want) {
            assert!(got.is_some_and(|g| (g - *want as f64).abs() <= 1.0), "{:?} for {want:?}", b.marks);
        }
    }
}

const TWO: [[usize; 5]; 2] = [[60, 100, 130, 180, 240], [40, 90, 150, 170, 220]];

fn two(ground: [u8; 3], fill: [u8; 3], cap: bool, dash: usize) -> Figure {
    let mut f = Figure::new(ground);
    f.boxed(100, TWO[0], fill, BLACK, cap, dash);
    f.boxed(260, TWO[1], fill, BLACK, cap, dash);
    f
}

#[test]
fn a_box_is_read_alike_filled_white_open_or_on_gray() {
    for (ground, fill) in [(WHITE, [31, 119, 180]), (WHITE, WHITE), ([229; 3], WHITE), ([229; 3], [229; 3]), ([229; 3], [255, 127, 14])] {
        are(&two(ground, fill, true, 0).found(), &TWO);
    }
}

#[test]
fn boxes_lying_down_are_read_as_those_standing() {
    are(&two(WHITE, [31, 119, 180], true, 0).found_lying(), &TWO);
}

#[test]
fn a_whisker_is_followed_over_its_dashes_and_ends_where_its_line_does() {
    are(&two(WHITE, WHITE, true, 5).found(), &TWO);
    are(&two(WHITE, WHITE, false, 0).found(), &TWO);
}

#[test]
fn outliers_do_not_lengthen_a_whisker_and_are_no_boxes() {
    let mut f = two(WHITE, WHITE, true, 0);
    for y in [20, 270, 285] {
        f.block((95, 105), (y, y + 10), BLACK);
        f.block((97, 103), (y + 2, y + 8), WHITE);
    }
    are(&f.found(), &TWO);
}

#[test]
fn a_bracket_over_two_boxes_is_neither_box_nor_whisker() {
    let mut f = two(WHITE, WHITE, true, 0);
    f.block((100, 260), (20, 22), BLACK);
    f.block((100, 102), (20, 30), BLACK);
    f.block((258, 260), (20, 30), BLACK);
    are(&f.found(), &TWO);
}

#[test]
fn a_mean_drawn_in_a_box_is_not_its_median() {
    let mut f = two(WHITE, WHITE, true, 0);
    f.block((94, 106), (148, 160), [200, 0, 0]);
    // and one that covers the middle of the median
    f.block((254, 266), (143, 155), [200, 0, 0]);
    are(&f.found(), &TWO);
}

#[test]
fn a_notched_box_is_read_at_its_edges_and_its_median_in_the_notch() {
    let mut f = Figure::new(WHITE);
    for (x, m) in [(100usize, TWO[0]), (260, [40, 90, 130, 190, 220])] {
        f.boxed(x, m, WHITE, BLACK, true, 0);
        // the notch: 12 deep at the median, 15 rows to each side of it
        for v in m[2] - 15..m[2] + 15 {
            let deep = 12 * (15 - v.abs_diff(m[2])) / 15;
            for (out, side) in [((x - 25, x - 25 + deep), (x - 25 + deep, x - 23 + deep)), ((x + 25 - deep, x + 25), (x + 23 - deep, x + 25 - deep))] {
                f.block(side, (v, v + 1), BLACK);
                f.block(out, (v, v + 1), WHITE);
            }
        }
    }
    are(&f.found(), &[TWO[0], [40, 90, 130, 190, 220]]);
}

#[test]
fn a_line_of_the_grid_through_a_box_is_no_whisker() {
    let mut f = Figure::new(WHITE);
    for x in [100, 260] {
        f.block((x - 1, x + 1), (0, 320), [200; 3]);
    }
    for y in [70, 140, 210, 280] {
        f.block((0, 420), (y, y + 1), [200; 3]);
    }
    f.boxed(100, TWO[0], [31, 119, 180], BLACK, false, 0);
    f.boxed(260, TWO[1], [31, 119, 180], BLACK, false, 0);
    are(&f.found(), &TWO);
}

#[test]
fn a_box_in_two_shades_has_its_median_where_they_meet() {
    let mut f = Figure::new(WHITE);
    for (x, m) in [(100usize, TWO[0]), (260, TWO[1])] {
        f.boxed(x, m, [49, 130, 189], [49, 130, 189], true, 0);
        f.block((x - 25, x + 25), (m[2], m[3] + 1), [158, 202, 225]);
    }
    for (b, want) in f.found().iter().zip(TWO) {
        assert!((b.marks[2].unwrap() - want[2] as f64).abs() <= 1.5, "{:?}", b.marks);
    }
}

#[test]
fn a_figure_with_no_boxes_gives_none() {
    let mut f = Figure::new(WHITE);
    f.block((0, 420), (300, 302), BLACK);
    let found = f.found();
    assert!(found.is_empty(), "{found:?}");
}
