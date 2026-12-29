//! The inks of a figure without a legend: which colors are lines of their own, and which the edge of another's.

mod common;

use common::read_png;
use plottracer_engine::auto_extract::{entries_from_inks, AreaRect};

/// Compression grayed a purple line until its color looks like the edge of the dark blue one's. It lies elsewhere, and
/// has more pixels than the blue line: both are series, and no speck of the blue one's darkest pixels is.
#[test]
fn a_grayed_line_beside_a_darker_one_is_a_series() {
    let im = read_png("fixtures/two-axes/compressed.png");
    let found = entries_from_inks(&im.data, im.width, im.height, AreaRect { x: 62.0, y: 20.0, width: 785.0, height: 621.0 });
    let colors: Vec<[f64; 3]> = found.iter().map(|e| e.entry.colour.unwrap()).collect();
    assert_eq!(colors.len(), 2, "{colors:?}");
    let near = |c: [f64; 3]| colors.iter().any(|q| (0..3).all(|k| (q[k] - c[k]).abs() < 30.0));
    assert!(near([140.0, 116.0, 164.0]) && near([44.0, 60.0, 92.0]), "{colors:?}");
}

/// A plot of 300 by 200 with rows of ink: at each x, (y, color) pairs.
fn drawn(at: impl Fn(usize) -> Vec<(usize, [u8; 3])>) -> Vec<[f64; 3]> {
    let (w, h) = (300, 200);
    let mut data = vec![255u8; w * h * 4];
    for x in 10..290 {
        for (y, c) in at(x) {
            data[(y * w + x) * 4..][..3].copy_from_slice(&c);
        }
    }
    entries_from_inks(&data, w, h, AreaRect { x: 0.0, y: 0.0, width: 300.0, height: 200.0 }).iter().map(|e| e.entry.colour.unwrap()).collect()
}

/// Compression leaves a red line in two reds, now one on top and now the other.
#[test]
fn two_shades_of_one_line_are_one_series() {
    let red = |x: usize| if (x / 7).is_multiple_of(2) { ([252, 4, 4], [212, 20, 20]) } else { ([212, 20, 20], [252, 4, 4]) };
    let found = drawn(|x| (0..5).map(|k| (150 - x / 3 + k, if k < 3 { red(x).0 } else { red(x).1 })).collect());
    assert_eq!(found.len(), 1, "{found:?}");
}

/// Two lines in two reds of their own cross once: beside each other only there.
#[test]
fn two_lines_in_two_reds_are_two_series() {
    let found = drawn(|x| (0..3).flat_map(|k| [(150 - x / 3 + k, [252, 4, 4]), (40 + x / 3 + k, [180, 20, 20])]).collect());
    assert_eq!(found.len(), 2, "{found:?}");
}

/// Nor is a line of another color that runs along the first all the way.
#[test]
fn a_line_along_one_of_another_color_is_a_series() {
    let found = drawn(|x| (0..3).flat_map(|k| [(150 - x / 3 + k, [252, 4, 4]), (153 - x / 3 + k, [20, 60, 220])]).collect());
    assert_eq!(found.len(), 2, "{found:?}");
}
