//! Degrees among an axis' labels: each case by its name.

use plottracer_core::algorithms::find_lines::from_drawing::{PlacedDrawing, PlacedShape};
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_engine::drawing_placement::PlacedText;
use plottracer_engine::label_calibration::{read_axes_from_labels, AxisFromLabels};

/// The X axis read from labels at these places under a frame, a tick over each.
fn x_axis(labels: &[(f64, &str)]) -> AxisFromLabels {
    let text = |s: &str, x: f64, y: f64| {
        let w = 4.0 * s.chars().count() as f64;
        PlacedText { str: s.into(), r#box: IBox { x0: x - w, y0: y - 6.0, x1: x + w, y1: y + 6.0 }, size: 12.0, confidence: Some(95.0), alternatives: None }
    };
    let line = |p: [f64; 2], q: [f64; 2]| PlacedShape { subs: vec![vec![p, q]], stroked: true, filled: false, stroke: [0.0; 3], fill: [0.0; 3], line_width: 1.0, dash: None, clip: None, confidence: None };
    let mut shapes = vec![line([100.0, 400.0], [500.0, 400.0]), line([100.0, 100.0], [100.0, 400.0])];
    shapes.extend(labels.iter().map(|&(x, _)| line([x, 400.0], [x, 406.0])));
    let mut words: Vec<PlacedText> = labels.iter().map(|&(x, s)| text(s, x, 418.0)).collect();
    for (y, s) in [(400.0, "0"), (250.0, "5"), (100.0, "9")] {
        shapes.push(line([94.0, y], [100.0, y]));
        words.push(text(s, 82.0, y));
    }
    read_axes_from_labels(&PlacedDrawing { px_per_pt: 1.0, text: Vec::new(), shapes }, &words, 600.0, 460.0).x
}

fn values(a: &AxisFromLabels) -> Vec<f64> {
    a.pairs.iter().map(|p| p.value).collect()
}

#[test]
fn ten_with_a_ring_among_powers_of_ten_is_no_ten_degrees() {
    let a = x_axis(&[(100.0, "10^-2"), (300.0, "10\u{b0}"), (500.0, "10^2")]);
    assert_eq!(values(&a), [0.01, 100.0], "{a:?}");
    let a = x_axis(&[(100.0, "10\u{b0}"), (300.0, "10^1"), (500.0, "10^2")]);
    assert_eq!(values(&a), [10.0, 100.0], "{a:?}");
}

#[test]
fn a_map_over_the_180th_meridian_is_not_read_through_zero() {
    let a = x_axis(&[(100.0, "170\u{b0}E"), (300.0, "180\u{b0}"), (500.0, "170\u{b0}W")]);
    assert_eq!(values(&a), [170.0, 180.0, 190.0], "{a:?}");
    assert_eq!(values(&x_axis(&[(100.0, "170\u{b0}E"), (500.0, "170\u{b0}W")])), [170.0, 190.0]);
    assert_eq!(values(&x_axis(&[(100.0, "20\u{b0}W"), (300.0, "0\u{b0}"), (500.0, "20\u{b0}E")])), [-20.0, 0.0, 20.0]);
}

#[test]
fn a_thousands_comma_before_a_degree_sign_is_not_a_decimal() {
    assert_eq!(values(&x_axis(&[(100.0, "0\u{b0}"), (300.0, "540\u{b0}"), (500.0, "1,080\u{b0}")])), [0.0, 540.0, 1080.0]);
}
