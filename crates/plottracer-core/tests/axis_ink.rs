//! docs/v3.8-autotrace-cases.md, "A second Y axis".
use plottracer_core::algorithms::axis_ink::{axis_in_the_ink_of, AxisSide::*};
use plottracer_core::algorithms::find_lines::ink::Box;

const RED: [f64; 3] = [200.0, 40.0, 40.0];
const BLUE: [f64; 3] = [30.0, 90.0, 180.0];
const BLACK: [f64; 3] = [0.0, 0.0, 0.0];
const PLOT: Box = Box { x0: 60.0, y0: 20.0, x1: 240.0, y1: 180.0 };

/// Three rows of print in each color, at the left and at the right of the plot.
fn figure(left: &[[f64; 3]], right: &[[f64; 3]]) -> Vec<u8> {
    let mut img = vec![255u8; 300 * 200 * 4];
    for (inks, x0) in [(left, 30), (right, 250)] {
        for (i, ink) in inks.iter().enumerate() {
            for (x, y) in (0..15).flat_map(|x| (0..3).map(move |y| (x0 + x, 40 + 20 * i + 6 * y))) {
                for k in 0..3 {
                    img[(y * 300 + x) * 4 + k] = ink[k] as u8;
                }
            }
        }
    }
    img
}

#[test]
fn each_axis_in_the_ink_of_its_series() {
    assert_eq!(axis_in_the_ink_of(&figure(&[BLUE], &[RED]), 300, 200, PLOT, None, &[RED, BLUE]), [Some(Right), Some(Left)]);
}

#[test]
fn a_black_series_on_the_black_axis_beside_a_colored_one() {
    assert_eq!(axis_in_the_ink_of(&figure(&[BLACK], &[RED]), 300, 200, PLOT, None, &[BLACK, RED]), [Some(Left), Some(Right)]);
}

#[test]
fn a_title_alone_in_color_says_it_too() {
    assert_eq!(axis_in_the_ink_of(&figure(&[BLACK, BLUE], &[BLACK, RED]), 300, 200, PLOT, None, &[BLUE, RED]), [Some(Left), Some(Right)]);
}

#[test]
fn black_axes_say_nothing() {
    assert_eq!(axis_in_the_ink_of(&figure(&[BLACK], &[BLACK]), 300, 200, PLOT, None, &[RED, BLUE, BLACK]), [None, None, None]);
}

#[test]
fn a_legend_beside_the_plot_is_no_axis() {
    let legend = Box { x0: 248.0, y0: 35.0, x1: 268.0, y1: 60.0 };
    assert_eq!(axis_in_the_ink_of(&figure(&[BLACK], &[RED, BLACK]), 300, 200, PLOT, Some(legend), &[RED]), [None]);
}
