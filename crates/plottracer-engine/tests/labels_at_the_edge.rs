//! Numbers printed close under the plot, a little inside the plot area the detector found, or along the top of it.
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_engine::label_calibration::AxisFromLabels;
use plottracer_engine::picture_axes::{picture_axes, CropRead, Detection};

fn det(cls: &str, x0: f64, y0: f64, x1: f64, y1: f64) -> Detection {
    Detection { cls: cls.into(), r#box: IBox { x0, y0, x1, y1 }, score: 0.9 }
}

/// Numbers with these middles, 17 high from `y0` down, along a plot area from 50 to 450 and 12 to 375.
fn along(numbers: &[(f64, &str)], y0: f64) -> AxisFromLabels {
    let mut dets = vec![det("plot_area", 50.0, 12.0, 450.0, 375.0)];
    dets.extend(numbers.iter().map(|n| det("x_tick_label", n.0 - 14.0, y0, n.0 + 14.0, y0 + 17.0)));
    let reads: Vec<_> = numbers.iter().map(|n| vec![CropRead { text: n.1.into(), confidence: 99.0 }]).collect();
    picture_axes(&dets, &reads, &[], 720.0, 430.0, None).x
}

fn values(a: &AxisFromLabels) -> Vec<f64> {
    a.pairs.iter().map(|p| p.value).collect()
}

const FIVE: [(f64, &str); 5] = [(90.0, "100"), (165.0, "200"), (240.0, "300"), (315.0, "400"), (390.0, "500")];

#[test]
fn numbers_close_under_the_plot_are_read_and_so_are_ones_that_reach_into_it() {
    for y0 in [385.0, 379.0, 375.0, 373.0, 370.0, 367.0] {
        let x = along(&FIVE, y0);
        assert!(x.ok(), "{y0}: {:?}", x.outcome);
        assert_eq!(values(&x), [100.0, 200.0, 300.0, 400.0, 500.0], "{y0}");
    }
}

#[test]
fn numbers_inside_the_plot_are_no_axis() {
    assert!(!along(&FIVE, 340.0).ok());
}

#[test]
fn numbers_along_the_top_are_the_axis_where_none_run_along_the_bottom() {
    let dets_y = -8.0;
    let x = along(&FIVE, dets_y);
    assert!(x.ok(), "{:?}", x.outcome);
    assert_eq!(values(&x), [100.0, 200.0, 300.0, 400.0, 500.0]);
    // two numbers in a title over it are none
    assert!(!along(&FIVE[..2], dets_y).ok());
}
