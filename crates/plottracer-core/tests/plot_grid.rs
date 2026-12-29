//! Gridlines told from series. Cases: docs/v3.8-autotrace-cases.md.

use plottracer_core::algorithms::plot_grid::{find_plot_grid, without_plot_grid, Area};

const W: usize = 300;
const H: usize = 200;
const PAPER: [f64; 3] = [255.0; 3];
const WHOLE: Area = Area { x0: 0, y0: 0, x1: W, y1: H };

struct Picture(Vec<u8>);

impl Picture {
    fn new() -> Self {
        Picture(vec![255; W * H * 4])
    }
    fn dot(&mut self, x: usize, y: usize, c: [u8; 3]) {
        let i = (y * W + x) * 4;
        self.0[i..i + 3].copy_from_slice(&c);
    }
    fn level(&mut self, y: usize, c: [u8; 3], dash: usize) {
        (0..W).filter(|x| dash == 0 || x / dash % 2 == 0).for_each(|x| self.dot(x, y, c));
    }
    /// A line two pixels thick, from the bottom left up.
    fn series(&mut self, c: [u8; 3]) {
        for x in 0..W {
            let y = 190 - x * 3 / 5;
            self.dot(x, y, c);
            self.dot(x, y - 1, c);
        }
    }
    fn found(&self) -> Vec<usize> {
        find_plot_grid(&self.0, W, H, PAPER, WHOLE).level
    }
}

const GRAY: [u8; 3] = [160, 160, 160];
const BLACK: [u8; 3] = [0, 0, 0];

#[test]
fn a_gray_grid_goes_and_the_line_over_it_stays() {
    let mut p = Picture::new();
    [40, 80, 120, 160].iter().for_each(|y| p.level(*y, GRAY, 0));
    p.series([20, 60, 140]);
    assert_eq!(p.found(), [40, 80, 120, 160]);
    let grid = find_plot_grid(&p.0, W, H, PAPER, WHOLE);
    let out = without_plot_grid(&p.0, W, H, PAPER, WHOLE, &grid);
    let mut want = Picture::new();
    want.series([20, 60, 140]);
    assert_eq!(out, want.0);
}

#[test]
fn a_dashed_black_grid_is_one_too() {
    let mut p = Picture::new();
    [50, 100, 150].iter().for_each(|y| p.level(*y, BLACK, 5));
    p.series(BLACK);
    assert_eq!(p.found(), [50, 100, 150]);
}

#[test]
fn one_level_line_is_data() {
    let mut p = Picture::new();
    p.level(70, BLACK, 5);
    assert!(p.found().is_empty());
}

#[test]
fn a_level_series_of_another_color_stays() {
    let mut p = Picture::new();
    [40, 80, 120, 160].iter().for_each(|y| p.level(*y, GRAY, 0));
    p.level(100, [200, 0, 0], 0);
    assert_eq!(p.found(), [40, 80, 120, 160]);
}

#[test]
fn level_lines_at_no_even_space_are_no_grid() {
    let mut p = Picture::new();
    [30, 77, 146].iter().for_each(|y| p.level(*y, BLACK, 0));
    assert!(p.found().is_empty());
}

#[test]
fn an_error_bar_that_stands_on_a_gridline_stays() {
    for bar in [[31, 78, 121], BLACK] {
        let bars = |p: &mut Picture| {
            for x in [60, 120, 180, 240] {
                (50..120).for_each(|y| (x - 1..=x).for_each(|x| p.dot(x, y, bar)));
            }
        };
        let (mut p, mut want) = (Picture::new(), Picture::new());
        for x in [60, 120, 180, 240] {
            (0..H).for_each(|y| p.dot(x, y, [220, 220, 220]));
        }
        bars(&mut p);
        bars(&mut want);
        let grid = find_plot_grid(&p.0, W, H, PAPER, WHOLE);
        assert_eq!(grid.upright, [60, 120, 180, 240]);
        assert_eq!(without_plot_grid(&p.0, W, H, PAPER, WHOLE, &grid), want.0);
    }
}
