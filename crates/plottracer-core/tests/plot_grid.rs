//! Gridlines told from series. Cases: docs/v3.8-autotrace-cases.md.

use plottracer_core::algorithms::plot_grid::{find_plot_grid, without_plot_grid, Area, PlotGrid};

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
        find_plot_grid(&self.0, W, H, PAPER, WHOLE, false).level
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
    let grid = find_plot_grid(&p.0, W, H, PAPER, WHOLE, false);
    let out = without_plot_grid(&p.0, W, H, PAPER, WHOLE, &grid);
    let mut want = Picture::new();
    want.series([20, 60, 140]);
    assert_eq!(out, want.0);
}

/// 3.8: a cross through zero is two lines, each alone: a series on a line chart may be level, on a scatter plot none is.
#[test]
fn a_rule_alone_is_one_on_a_scatter_plot_only() {
    let mut p = Picture::new();
    p.level(70, BLACK, 0);
    (0..H).for_each(|y| p.dot(130, y, BLACK));
    p.series([20, 60, 140]);
    assert_eq!(find_plot_grid(&p.0, W, H, PAPER, WHOLE, false), PlotGrid::default());
    let rules = find_plot_grid(&p.0, W, H, PAPER, WHOLE, true);
    assert_eq!((&rules.level[..], &rules.upright[..]), (&[70][..], &[130][..]));
    let mut want = Picture::new();
    want.series([20, 60, 140]);
    let out = without_plot_grid(&p.0, W, H, PAPER, WHOLE, &rules);
    let left = out.chunks(4).zip(want.0.chunks(4)).filter(|(a, b)| a != b).count();
    assert!(left < 12, "{left} pixels differ, where they cross the series");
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
        let grid = find_plot_grid(&p.0, W, H, PAPER, WHOLE, false);
        assert_eq!(grid.upright, [60, 120, 180, 240]);
        assert_eq!(without_plot_grid(&p.0, W, H, PAPER, WHOLE, &grid), want.0);
    }
}

#[test]
fn a_grid_seen_through_a_band_goes_too() {
    // a band over the middle half, and the grid through it: weaker there, and on the band's own color
    let (band, through) = ([228, 216, 238], [172, 160, 182]);
    let shade = |p: &mut Picture| (60..140).for_each(|y| (0..W).for_each(|x| p.dot(x, y, band)));
    let (mut p, mut want) = (Picture::new(), Picture::new());
    shade(&mut p);
    shade(&mut want);
    for x in [50, 100, 150, 200, 250] {
        (0..H).for_each(|y| p.dot(x, y, if (60..140).contains(&y) { through } else { [176, 176, 176] }));
    }
    for y in [40, 80, 120, 160] {
        (0..W).for_each(|x| p.dot(x, y, if (60..140).contains(&y) { through } else { [176, 176, 176] }));
    }
    p.series([148, 103, 189]);
    want.series([148, 103, 189]);
    let grid = find_plot_grid(&p.0, W, H, PAPER, WHOLE, false);
    assert_eq!((&grid.level[..], &grid.upright[..]), (&[40, 80, 120, 160][..], &[50, 100, 150, 200, 250][..]));
    let out = without_plot_grid(&p.0, W, H, PAPER, WHOLE, &grid);
    let left = (0..W * H).filter(|i| out[i * 4..i * 4 + 3] != want.0[i * 4..i * 4 + 3]).count();
    // where two gridlines or a gridline and the line cross, a few pixels
    assert!(left <= 60, "{left} pixels differ");
}

#[test]
fn an_open_marker_on_a_gridline_keeps_its_outline() {
    let ring = |p: &mut Picture| {
        for k in 0..=6 {
            [(97 + k, 57), (97 + k, 63), (97, 57 + k), (103, 57 + k)].iter().for_each(|(x, y)| p.dot(*x, *y, BLACK));
        }
    };
    let (mut p, mut want) = (Picture::new(), Picture::new());
    for x in [50, 100, 150, 200, 250] {
        (0..H).for_each(|y| p.dot(x, y, GRAY));
    }
    ring(&mut p);
    ring(&mut want);
    let grid = find_plot_grid(&p.0, W, H, PAPER, WHOLE, false);
    let out = without_plot_grid(&p.0, W, H, PAPER, WHOLE, &grid);
    // the gridline may stay between the two edges, nothing of the marker may go
    let lost = (0..W * H).filter(|i| want.0[i * 4] == 0 && out[i * 4] != 0).count();
    let gained = (0..W * H).filter(|i| want.0[i * 4] != 0 && out[i * 4] == 0).count();
    assert_eq!((lost, gained), (0, 0));
}

#[test]
fn two_limits_at_ticks_are_no_grid() {
    // at 0.4 and 0.5 of the way, where a grid would have nine lines
    let mut p = Picture::new();
    [120, 150].iter().for_each(|x| (0..H).filter(|y| y / 6 % 2 == 0).for_each(|y| p.dot(*x, y, GRAY)));
    assert!(find_plot_grid(&p.0, W, H, PAPER, WHOLE, false).upright.is_empty());
}

#[test]
fn a_grid_drawn_over_a_band_goes_too() {
    let mut p = Picture::new();
    let mut want = Picture::new();
    for q in [&mut p, &mut want] {
        (60..140).for_each(|y| (0..W).for_each(|x| q.dot(x, y, [255, 216, 182])));
    }
    [50, 100, 150, 200, 250].iter().for_each(|x| (0..H).for_each(|y| p.dot(*x, y, [176, 176, 176])));
    let grid = find_plot_grid(&p.0, W, H, PAPER, WHOLE, false);
    assert_eq!(grid.upright, [50, 100, 150, 200, 250]);
    assert_eq!(without_plot_grid(&p.0, W, H, PAPER, WHOLE, &grid), want.0);
}
