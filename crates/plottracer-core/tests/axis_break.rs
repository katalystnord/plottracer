//! Axes that leave out a stretch. Cases: `docs/v3.6-broken-axes-cases.md`.

use plottracer_core::model::axes::bar::BarAxes;
use plottracer_core::model::axes::types::PixelReadableAxes;
use plottracer_core::model::axes::xy::XYAxes;
use plottracer_core::model::calibration::Calibration;
use plottracer_core::model::date_conversion::EPOCH_UTC;

/// (px, py, dx, dy)
fn cal(points: &[(f64, f64, &str, &str)]) -> Calibration {
    let mut c = Calibration::new(Some(2));
    for (px, py, dx, dy) in points {
        c.add_point(*px, *py, Some((*dx).into()), Some((*dy).into()), None);
    }
    c
}

/// Y: 0 at 500 and 10 at 400; the break at 350; past it 100 at 300 and 120 at 200, so 0.2 for each pixel, not 0.1.
fn broken_y(at: f64, past: [(f64, &str); 2]) -> XYAxes {
    let mut a = XYAxes::new();
    a.set_broken(false, true);
    let points = [(100.0, 500.0, "0", ""), (300.0, 500.0, "20", ""), (100.0, 500.0, "", "0"), (100.0, 400.0, "", "10"), (100.0, at, "", ""), (100.0, past[0].0, "", past[0].1), (100.0, past[1].0, "", past[1].1)];
    a.calibrate(&cal(&points), false, false, false, &EPOCH_UTC);
    a
}

fn near(got: f64, want: f64) {
    assert!((got - want).abs() < 1e-9, "{got} is not {want}");
}

#[test]
fn each_side_of_the_break_is_read_by_its_own_scale() {
    let a = broken_y(350.0, [(300.0, "100"), (200.0, "120")]);
    for (py, want) in [(500.0, 0.0), (450.0, 5.0), (360.0, 14.0), (340.0, 92.0), (300.0, 100.0), (150.0, 130.0)] {
        let got = a.pixel_to_data(200.0, py);
        near(got[1], want);
        near(got[0], 10.0);
        let back = a.data_to_pixel(got[0], got[1]);
        near(back.0, 200.0);
        near(back.1, py);
    }
}

#[test]
fn a_value_in_the_stretch_left_out_has_no_place() {
    let a = broken_y(350.0, [(300.0, "100"), (200.0, "120")]);
    assert!(a.data_to_pixel(5.0, 50.0).1.is_nan());
    assert!(a.data_to_pixel(5.0, 14.9).1.is_finite() && a.data_to_pixel(5.0, 90.1).1.is_finite());
}

#[test]
fn a_break_on_the_wrong_side_and_numbers_the_wrong_way_are_refused() {
    use plottracer_core::model::axes::axis_break::{BREAK_SIDES, BREAK_VALUES, BREAK_WAY};
    let why = |a: XYAxes| (plottracer_core::model::axes::types::Axes::is_calibrated(&a), a.break_fault());
    assert_eq!(why(broken_y(450.0, [(300.0, "100"), (200.0, "120")])), (false, Some(BREAK_SIDES)));
    assert_eq!(why(broken_y(250.0, [(300.0, "100"), (200.0, "120")])), (false, Some(BREAK_SIDES)));
    assert_eq!(why(broken_y(350.0, [(300.0, "120"), (200.0, "100")])), (false, Some(BREAK_WAY)));
    assert_eq!(why(broken_y(350.0, [(300.0, "100"), (200.0, "many")])), (false, Some(BREAK_VALUES)));
}

#[test]
fn both_axes_can_be_broken_and_logarithmic() {
    let mut a = XYAxes::new();
    a.set_broken(true, true);
    let points = [
        (100.0, 500.0, "1", ""), (200.0, 500.0, "10", ""), (100.0, 500.0, "", "1"), (100.0, 400.0, "", "10"),
        (250.0, 500.0, "", ""), (300.0, 500.0, "1000", ""), (400.0, 500.0, "10000", ""),
        (100.0, 350.0, "", ""), (100.0, 300.0, "", "10000"), (100.0, 250.0, "", "100000"),
    ];
    assert!(a.calibrate(&cal(&points), true, true, false, &EPOCH_UTC), "{:?}", a.break_fault());
    let got = a.pixel_to_data(350.0, 275.0);
    assert!((got[0] / 1000.0 / 10f64.sqrt() - 1.0).abs() < 1e-9 && (got[1] / 10000.0 / 10f64.sqrt() - 1.0).abs() < 1e-9, "{got:?}");
    let got = a.pixel_to_data(150.0, 450.0);
    assert!((got[0] / 10f64.sqrt() - 1.0).abs() < 1e-9 && (got[1] / 10f64.sqrt() - 1.0).abs() < 1e-9, "{got:?}");
}

#[test]
fn a_bar_s_value_axis_is_read_on_both_sides_standing_and_lying() {
    for lying in [false, true] {
        let at = |v: f64| if lying { (600.0 - v, 50.0) } else { (50.0, v) };
        let mut a = BarAxes::new();
        a.set_broken(true);
        let p = |v: f64, s: &'static str| (at(v).0, at(v).1, "", s);
        let points = [p(500.0, "0"), p(400.0, "10"), (0.0, 0.0, "", ""), (0.0, 0.0, "", ""), p(350.0, ""), p(300.0, "100"), p(200.0, "120")];
        assert!(a.calibrate(&cal(&points), false, lying), "{:?}", a.break_fault());
        for (v, want) in [(450.0, 5.0), (340.0, 92.0), (150.0, 130.0)] {
            near(a.pixel_to_data(at(v).0, at(v).1)[0], want);
            let back = a.data_to_pixel(want);
            near(if lying { 600.0 - back.0 } else { back.1 }, v);
        }
        assert!(a.data_to_pixel(50.0).0.is_nan());
    }
}
