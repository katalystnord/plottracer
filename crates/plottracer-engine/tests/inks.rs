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
