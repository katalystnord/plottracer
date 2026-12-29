//! The rows of a forest plot, found on a picture. Cases: `docs/v3.6-forest-cases.md`.

use plottracer_core::algorithms::box_find::FoundBox;
use plottracer_core::algorithms::interval_find::find_intervals;
use plottracer_core::algorithms::sample_pixel::PixelSource;

const W: usize = 400;
const H: usize = 240;
const BLACK: [u8; 3] = [0, 0, 0];
const BLUE: [u8; 3] = [31, 78, 121];

struct Picture(Vec<u8>);

impl Picture {
    fn new() -> Self {
        Picture(vec![255; W * H * 4])
    }

    /// Filled, both ends included.
    fn rect(&mut self, x: (usize, usize), y: (usize, usize), c: [u8; 3]) -> &mut Self {
        for v in y.0..=y.1 {
            for u in x.0..=x.1 {
                self.0[(v * W + u) * 4..][..3].copy_from_slice(&c);
            }
        }
        self
    }

    fn disc(&mut self, x: usize, y: usize, r: f64, c: [u8; 3]) -> &mut Self {
        for v in 0..H {
            for u in 0..W {
                if (u as f64 - x as f64).hypot(v as f64 - y as f64) <= r {
                    self.rect((u, u), (v, v), c);
                }
            }
        }
        self
    }

    fn diamond(&mut self, x: usize, y: usize, wide: usize, high: usize, c: [u8; 3]) -> &mut Self {
        for d in 0..=high {
            let half = (wide as f64 * (1.0 - d as f64 / high as f64)).round() as usize;
            self.rect((x - half, x + half), (y - d, y - d), c).rect((x - half, x + half), (y + d, y + d), c);
        }
        self
    }

    /// A row: the interval as a line 2 px thick and its marker as a square.
    fn row(&mut self, ends: (usize, usize), at: usize, y: usize) -> &mut Self {
        self.rect(ends, (y, y + 1), BLACK).rect((at - 5, at + 5), (y - 5, y + 6), BLUE)
    }

    fn read(&self) -> Vec<[Option<f64>; 3]> {
        self.found(true).iter().map(|b| [b.marks[0], b.marks[2], b.marks[4]]).collect()
    }

    fn found(&self, lying: bool) -> Vec<FoundBox> {
        find_intervals(&PixelSource { data: &self.0, width: W, height: H }, (0.0, 0.0, W as f64, H as f64), lying)
    }
}

#[track_caller]
fn same(got: &[[Option<f64>; 3]], want: &[[f64; 3]]) {
    assert_eq!(got.len(), want.len(), "{got:?}");
    for (g, w) in got.iter().zip(want) {
        for (g, w) in g.iter().zip(w) {
            assert!(if w.is_nan() { g.is_none() } else { g.is_some_and(|g| (g - w).abs() <= 1.0) }, "{got:?}");
        }
    }
}

const NONE: f64 = f64::NAN;

#[test]
fn a_marker_on_a_line_is_an_estimate_and_its_two_ends() {
    let mut p = Picture::new();
    p.row((50, 200), 120, 40).row((90, 300), 170, 90).row((20, 90), 40, 140);
    same(&p.read(), &[[50.0, 120.0, 200.0], [90.0, 170.0, 300.0], [20.0, 40.0, 90.0]]);
    // the marker's own color tells series apart
    assert!(p.found(true).iter().all(|b| b.fill == [31.0, 78.0, 121.0]));
}

#[test]
fn caps_at_the_ends_are_no_markers() {
    let mut p = Picture::new();
    for (y, at) in [(40, 120), (100, 160)] {
        p.row((50, 250), at, y).rect((50, 51), (y - 6, y + 7), BLACK).rect((249, 250), (y - 6, y + 7), BLACK);
    }
    same(&p.read(), &[[50.0, 120.0, 250.0], [50.0, 160.0, 250.0]]);
}

#[test]
fn the_line_of_no_effect_is_no_marker_whole_or_dashed() {
    for step in [1, 9] {
        let mut p = Picture::new();
        p.row((50, 250), 120, 40).row((90, 300), 160, 100);
        for y in (0..H).step_by(step) {
            p.rect((200, 200), (y, (y + step.min(5) - 1).min(H - 1)), BLACK);
        }
        same(&p.read(), &[[50.0, 120.0, 250.0], [90.0, 160.0, 300.0]]);
    }
}

#[test]
fn a_grid_and_shaded_rows_are_no_intervals() {
    let mut p = Picture::new();
    p.rect((0, W - 1), (70, 129), [235, 240, 246]);
    for y in [40, 100, 160] {
        p.rect((0, W - 1), (y, y), [200, 200, 200]);
    }
    for x in (20..W).step_by(60) {
        p.rect((x, x), (0, H - 1), [200, 200, 200]);
    }
    p.row((50, 250), 120, 40).row((90, 300), 170, 100).row((60, 130), 100, 160);
    same(&p.read(), &[[50.0, 120.0, 250.0], [90.0, 170.0, 300.0], [60.0, 100.0, 130.0]]);
}

#[test]
fn an_open_marker_counts_whole_with_or_without_the_line_through_it() {
    let mut p = Picture::new();
    for (y, through) in [(40, true), (100, false)] {
        p.rect((50, 250), (y, y + 1), BLACK).disc(120, y, 7.0, BLACK).disc(120, y, 5.0, [255, 255, 255]);
        if through {
            p.rect((50, 250), (y, y + 1), BLACK);
        }
    }
    same(&p.read(), &[[50.0, 120.0, 250.0], [50.0, 120.0, 250.0]]);
}

#[test]
fn a_marker_wider_than_its_interval_has_no_ends() {
    let mut p = Picture::new();
    p.row((50, 200), 120, 40).disc(170, 100, 6.0, BLUE);
    same(&p.read(), &[[50.0, 120.0, 200.0], [NONE, 170.0, NONE]]);
}

#[test]
fn a_wide_diamond_is_the_estimate_with_its_ends_at_its_points() {
    let mut p = Picture::new();
    p.row((50, 200), 120, 40).diamond(150, 100, 30, 7, BLUE);
    same(&p.read(), &[[50.0, 120.0, 200.0], [120.0, 150.0, 180.0]]);
}

/// An arrow says that the interval goes on: where it ends is not drawn.
#[test]
fn an_arrow_at_an_end_leaves_that_end_open() {
    let mut p = Picture::new();
    p.row((50, 200), 120, 40).row((90, 390), 170, 100);
    for d in 0..8 {
        p.rect((390 - d, 390 - d), (100 - d / 2, 101 + d / 2), BLACK);
    }
    same(&p.read(), &[[50.0, 120.0, 200.0], [90.0, 170.0, NONE]]);
}

/// The estimate is often a short stroke across the line.
#[test]
fn a_stroke_across_the_line_is_a_marker() {
    let mut p = Picture::new();
    p.rect((50, 250), (40, 41), BLACK).rect((120, 121), (34, 47), BLACK).rect((90, 300), (100, 101), BLACK).rect((170, 171), (94, 107), BLACK);
    same(&p.read(), &[[50.0, 120.5, 250.0], [90.0, 170.5, 300.0]]);
}

#[test]
fn two_series_in_a_row_are_two_marks() {
    let mut p = Picture::new();
    p.row((50, 200), 120, 40).row((80, 260), 160, 58).row((60, 150), 100, 120).row((90, 190), 130, 138);
    same(&p.read(), &[[50.0, 120.0, 200.0], [80.0, 160.0, 260.0], [60.0, 100.0, 150.0], [90.0, 130.0, 190.0]]);
}

#[test]
fn an_empty_plot_and_a_plain_line_have_none() {
    assert!(Picture::new().read().is_empty());
    let mut p = Picture::new();
    p.rect((50, 250), (40, 41), BLACK);
    assert!(p.read().is_empty());
}
