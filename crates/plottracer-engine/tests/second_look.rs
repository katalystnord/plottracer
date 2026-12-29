//! `docs/v3.7-check-cases.md`: the record laid back over the figure.

use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_engine::second_look::{second_look, Figure, Odd, Recorded, SecondLook};
use plottracer_engine::seen_markers::{SeenMarker, FAMILIES, FILLS};

const W: usize = 600;
const H: usize = 400;
const BLUE: [u8; 3] = [0, 0, 200];
const RED: [u8; 3] = [200, 0, 0];

struct Drawn {
    rgba: Vec<u8>,
    seen: Vec<SeenMarker>,
    not_data: Vec<IBox>,
}

fn paper() -> Drawn {
    Drawn { rgba: vec![255; W * H * 4], seen: Vec::new(), not_data: Vec::new() }
}

/// The course of the line in these figures.
fn y(x: usize) -> usize {
    300 - x / 3 + x * x / 4000
}

impl Drawn {
    fn dot(&mut self, x: usize, y: usize, r: usize, c: [u8; 3]) {
        for y in y - r..=y + r {
            for x in x - r..=x + r {
                self.rgba[(y * W + x) * 4..][..3].copy_from_slice(&c);
            }
        }
    }

    fn line(mut self, c: [u8; 3], up: usize) -> Self {
        (40..560).for_each(|x| self.dot(x, y(x) - up, 1, c));
        self
    }

    fn marker(&mut self, x: usize, y: usize, c: [u8; 3]) {
        self.dot(x, y, 4, c);
        let (mut shape, mut fill) = ([0.0; FAMILIES], [0.0; FILLS]);
        (shape[1], fill[0]) = (1.0, 1.0);
        self.seen.push(SeenMarker { x: x as f64 + 0.5, y: y as f64 + 0.5, width: 9.0, score: 0.9, shape, fill });
    }

    fn look(&self, series: &[Recorded]) -> SecondLook {
        second_look(&Figure { rgba: &self.rgba, width: W, height: H, paper: [255.0; 3], region: IBox { x0: 20.0, y0: 20.0, x1: 580.0, y1: 380.0 }, not_data: &self.not_data, markers: Some(&self.seen) }, series)
    }
}

/// The line recorded from here to there, a point every so many px.
fn along(x: std::ops::Range<usize>, step: usize, followed: bool) -> Recorded {
    Recorded { points: x.step_by(step).map(|x| [x as f64 + 0.5, y(x) as f64 + 0.5]).collect(), followed }
}

fn points(at: &[(usize, usize)]) -> Recorded {
    Recorded { points: at.iter().map(|p| [p.0 as f64 + 0.5, p.1 as f64 + 0.5]).collect(), followed: false }
}

fn kinds(l: &SecondLook) -> Vec<(usize, Odd, usize)> {
    l.odd.iter().map(|d| (d.series, d.odd, d.count)).collect()
}

const PLACES: [(usize, usize); 6] = [(60, 60), (150, 200), (240, 120), (330, 310), (420, 90), (510, 250)];

fn scatter() -> Drawn {
    let mut f = paper();
    PLACES.iter().for_each(|p| f.marker(p.0, p.1, BLUE));
    f
}

#[test]
fn a_stretch_of_a_line_that_was_not_read_is_listed_at_its_middle() {
    let l = paper().line(BLUE, 0).look(&[along(40..380, 3, true)]);
    assert_eq!(kinds(&l), [(0, Odd::NotRecorded, 1)]);
    let at = l.odd[0].at;
    assert!((at[0] - 473.0).abs() < 6.0 && (at[1] - y(473) as f64).abs() < 8.0, "{at:?}");
}

#[test]
fn a_marker_without_a_point_is_listed() {
    let l = scatter().look(&[points(&PLACES[..5])]);
    assert_eq!(kinds(&l), [(0, Odd::NoPoint, 1)]);
    assert_eq!(l.odd[0].at, [510.5, 250.5]);
}

#[test]
fn points_on_a_printed_name_in_the_markers_color_are_on_no_marker() {
    let mut f = scatter();
    // letters: as large as the markers, and none of them
    [(300, 200), (312, 200), (324, 200)].iter().for_each(|p| f.dot(p.0, p.1, 3, BLUE));
    let all: Vec<_> = PLACES.iter().copied().chain([(300, 200), (312, 200), (324, 200)]).collect();
    assert_eq!(kinds(&f.look(&[points(&all)])), [(0, Odd::NoMarker, 3)]);
}

#[test]
fn a_point_on_bare_paper_is_listed_and_one_under_another_line_is_not() {
    let mut f = paper().line(BLUE, 0);
    let mut s = along(40..561, 40, false);
    s.points[6] = [280.5, 60.5];
    assert_eq!(kinds(&f.look(&[s])), [(0, Odd::NotDrawn, 1)]);
    // the red line lies over this stretch
    (200..260).for_each(|x| f.dot(x, y(x), 2, RED));
    let red = Recorded { points: (200..260).step_by(3).map(|x| [x as f64, y(x) as f64]).collect(), followed: true };
    assert_eq!(f.look(&[along(40..560, 3, true), red]), SecondLook::default());
}

#[test]
fn what_was_read_whole_has_nothing_listed() {
    assert_eq!(paper().line(BLUE, 0).look(&[along(40..560, 3, true)]), SecondLook::default());
    assert_eq!(scatter().look(&[points(&PLACES)]), SecondLook::default());
}

#[test]
fn a_line_sampled_by_hand_misses_only_what_lies_beyond_its_ends() {
    let f = paper().line(BLUE, 0);
    assert_eq!(f.look(&[along(40..561, 40, false)]), SecondLook::default());
    let l = f.look(&[along(160..561, 40, false)]);
    assert_eq!(kinds(&l), [(0, Odd::NotRecorded, 1)]);
    assert!(l.odd[0].at[0] < 160.0);
}

#[test]
fn one_color_in_two_series_is_missing_from_neither() {
    let f = paper().line(BLUE, 0).line(BLUE, 80);
    let upper = Recorded { points: along(40..560, 3, true).points.iter().map(|p| [p[0], p[1] - 80.0]).collect(), followed: true };
    assert_eq!(f.look(&[along(40..560, 3, true), upper]), SecondLook::default());
    assert_eq!(kinds(&f.look(&[along(40..560, 3, true)])), [(0, Odd::NotRecorded, 1)], "with the one alone the other is missing");
}

#[test]
fn the_legend_a_grid_line_and_the_frame_are_not_missing() {
    let mut f = paper().line(BLUE, 0);
    (20..580).for_each(|x| [24, 200, 376].into_iter().for_each(|y| f.dot(x, y, 0, BLUE)));
    (20..380).for_each(|y| [24, 300].into_iter().for_each(|x| f.dot(x, y, 0, BLUE)));
    // a legend's sample, slanting so that it is no straight run
    (400..450).for_each(|x| f.dot(x, 40 + (x - 400) / 2, 1, BLUE));
    assert_eq!(kinds(&f.look(&[along(40..560, 3, true)])), [(0, Odd::NotRecorded, 1)]);
    f.not_data.push(IBox { x0: 395.0, y0: 30.0, x1: 470.0, y1: 75.0 });
    assert_eq!(f.look(&[along(40..560, 3, true)]), SecondLook::default());
}

#[test]
fn an_error_bar_in_the_lines_color_is_no_line_that_was_not_read() {
    let mut f = paper().line(BLUE, 0);
    for x in [100, 200, 300, 400] {
        (y(x) - 40..y(x) + 40).for_each(|y| f.dot(x, y, 1, BLUE));
        (x - 6..x + 7).for_each(|a| [y(x) - 40, y(x) + 40].into_iter().for_each(|y| f.dot(a, y, 0, BLUE)));
    }
    assert_eq!(f.look(&[along(40..560, 3, true)]), SecondLook::default());
}

#[test]
fn points_on_no_one_color_cannot_be_checked_and_that_is_said() {
    let l = paper().line(BLUE, 0).look(&[points(&[(100, 50), (200, 50), (300, 50)])]);
    assert_eq!(l, SecondLook { odd: Vec::new(), unknown: vec![0] });
}
