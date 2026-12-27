//! Degrees typed on polar axes.

use plottracer_engine::calibration_session::CalibrationSession;
use plottracer_engine::axes_type_configs::config_by_id;

fn polar(radians: bool) -> CalibrationSession {
    let mut s = CalibrationSession::new(config_by_id("polar").unwrap());
    if radians {
        s.set_option("isDegrees", "false");
    }
    s.handle_calibration_click(200.0, 200.0);
    s.handle_calibration_click(300.0, 200.0);
    s
}

#[test]
fn degrees_typed_on_a_polar_axis_in_radians_are_converted() {
    for (radians, want) in [(true, std::f64::consts::FRAC_PI_2), (false, 90.0)] {
        let mut s = polar(radians);
        assert!(s.confirm_calibration_values(&["1".into(), "90\u{b0}".into()]), "{:?}", s.get_calibration_error());
        let got: f64 = s.get_placed_points().get("p1").unwrap().values[1].parse().unwrap();
        assert!((got - want).abs() < 1e-9, "{got}");
    }
}

#[test]
fn a_radius_has_no_degrees() {
    let mut s = polar(false);
    assert!(s.confirm_calibration_values(&["45\u{b0}".into(), "0".into()]));
    assert_eq!(s.get_placed_points().get("p1").unwrap().values[0], "45\u{b0}", "left for the check that wants a number");
}
