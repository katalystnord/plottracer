//! Whether an ink is markers by themselves or a line with markers on it.

use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_engine::seen_markers::{a_scatter_plot, hardly_seen, loose_markers, may_be_markers, SeenMarker, Shared, FAMILIES, FILLS};

const W: usize = 400;
const H: usize = 300;

struct Figure {
    rgba: Vec<u8>,
    seen: Vec<SeenMarker>,
}

impl Figure {
    fn new() -> Self {
        Figure { rgba: vec![255; W * H * 4], seen: Vec::new() }
    }

    fn dot(&mut self, x: usize, y: usize, r: usize) {
        for y in y - r..=y + r {
            for x in x - r..=x + r {
                self.rgba[(y * W + x) * 4..][..3].copy_from_slice(&[0, 0, 200]);
            }
        }
    }

    fn see(&mut self, x: usize, y: usize, width: f64) {
        let (mut shape, mut fill) = ([0.0; FAMILIES], [0.0; FILLS]);
        (shape[1], fill[0]) = (1.0, 1.0);
        self.seen.push(SeenMarker { x: x as f64 + 0.5, y: y as f64 + 0.5, width, score: 0.9, shape, fill });
    }

    fn marker(&mut self, x: usize, y: usize) {
        self.dot(x, y, 4);
        self.see(x, y, 9.0);
    }

    fn loose(&self) -> Option<usize> {
        loose_markers(&self.seen, &self.blue(), false, false).map(|p| p.len())
    }

    fn blue(&self) -> Shared<'_> {
        Shared {
            rgba: &self.rgba,
            width: W,
            height: H,
            paper: [255.0; 3],
            region: IBox { x0: 10.0, x1: 390.0, y0: 10.0, y1: 290.0 },
            not_data: &[],
            ink: [0.0, 0.0, 200.0],
            other_inks: &[],
            samples: &[],
            other_samples: &[],
        }
    }
}

/// Markers here and there, as a scatter plot has them.
fn scattered(n: usize) -> Figure {
    let mut f = Figure::new();
    (0..n).for_each(|i| f.marker(40 + (i * 97) % 320, 40 + (i * 61) % 220));
    f
}

#[test]
fn markers_with_a_frame_and_a_zero_line_in_their_ink_are_markers() {
    let mut f = scattered(12);
    (20..380).for_each(|x| [25, 275].into_iter().for_each(|y| f.dot(x, y, 1)));
    (25..275).for_each(|y| [22, 378].into_iter().for_each(|x| f.dot(x, y, 1)));
    assert_eq!(f.loose(), Some(12));
}

#[test]
fn markers_a_line_joins_are_a_line() {
    let mut f = Figure::new();
    let y = |x: usize| 250 - x / 2;
    (40..=360).for_each(|x| f.dot(x, y(x), 1));
    (0..9).for_each(|k| f.marker(40 + 40 * k, y(40 + 40 * k)));
    assert_eq!(f.loose(), None);
}

#[test]
fn the_dots_of_a_dotted_line_are_a_line() {
    let mut f = Figure::new();
    (0..20).for_each(|k| f.marker(40 + 16 * k, 250 - 8 * k));
    assert_eq!(f.loose(), None);
}

#[test]
fn a_few_dashes_that_pass_for_markers_are_a_line() {
    let mut f = Figure::new();
    for k in 0..14 {
        (0..5).for_each(|i| f.dot(30 + 25 * k + i, 150, 1));
    }
    // three far apart, as a marker model takes them
    [1, 6, 11].into_iter().for_each(|k| f.see(30 + 25 * k + 2, 150, 4.0));
    assert_eq!(f.loose(), None);
}

#[test]
fn three_markers_by_themselves_are_markers_and_two_are_too_few_to_say() {
    assert_eq!(scattered(3).loose(), Some(3));
    assert_eq!(scattered(2).loose(), None);
}

#[test]
fn a_figure_is_a_scatter_plot_by_all_its_markers_and_then_one_marker_of_an_ink_is_enough() {
    let mut f = scattered(6);
    // one of another ink, with a name set against it
    f.marker(200, 150);
    let red = |f: &mut Figure, x: usize, y: usize| f.rgba[(y * W + x) * 4..][..3].copy_from_slice(&[200, 0, 0]);
    (145..156).for_each(|y| (195..240).for_each(|x| red(&mut f, x, y)));
    let s = Shared { ink: [200.0, 0.0, 0.0], ..f.blue() };
    assert!(a_scatter_plot(&f.seen, &s));
    assert_eq!(loose_markers(&f.seen, &s, true, false).map(|p| p.len()), Some(1));
    assert_eq!(loose_markers(&f.seen, &s, false, false), None);
}

/// 3.8: markers in a row close together pass for a line's, but not on a figure that looks like a scatter plot.
#[test]
fn on_a_figure_that_looks_like_a_scatter_plot_markers_are_markers_however_they_stand() {
    let mut f = Figure::new();
    (0..20).for_each(|k| f.marker(40 + 16 * k, 250 - 8 * k));
    assert_eq!(loose_markers(&f.seen, &f.blue(), true, false), None);
    assert_eq!(loose_markers(&f.seen, &f.blue(), true, true).map(|p| p.len()), Some(20));
}

#[test]
fn a_line_with_markers_is_no_scatter_plot() {
    let mut f = Figure::new();
    let y = |x: usize| 250 - x / 2;
    (40..=360).for_each(|x| f.dot(x, y(x), 1));
    (0..9).for_each(|k| f.marker(40 + 40 * k, y(40 + 40 * k)));
    assert!(!a_scatter_plot(&f.seen, &f.blue()));
}

#[test]
fn a_dot_the_model_overlooked_may_be_a_marker_and_a_letter_of_its_ink_is_none() {
    let mut f = scattered(6);
    f.dot(200, 150, 4);
    // a letter as large: a T
    (296..=304).for_each(|x| f.dot(x, 97, 0));
    (97..=105).for_each(|y| f.dot(300, y, 0));
    let places = [(200.5, 150.5), (300.5, 101.0), (f.seen[0].x, f.seen[0].y)].map(|(x, y)| plottracer_core::algorithms::segment_fill::Point2D { x, y });
    assert_eq!(may_be_markers(&places, &f.seen, &f.blue()).0, [true, false, true]);
}

/// Of a hundred thin rings the model saw one, and that one took the place of all that were read by their color.
#[test]
fn one_marker_seen_says_nothing_about_many_read_by_color() {
    let f = scattered(1);
    assert!(hardly_seen(36, &f.seen, &f.blue()));
    assert!(!hardly_seen(3, &f.seen, &f.blue()));
    let f = scattered(12);
    assert!(!hardly_seen(100, &f.seen, &f.blue()), "enough to know them by");
}
