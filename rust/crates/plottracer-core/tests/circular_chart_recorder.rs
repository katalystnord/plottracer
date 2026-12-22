mod common;
use common::*;
use plottracer_core::model::axes::circular_chart_recorder::*;
use plottracer_core::model::axes::types::{Axes, PixelReadableAxes};
use plottracer_core::model::calibration::{CalValue, Calibration};
use plottracer_core::model::date_conversion::{days_from_civil, fields_of, Clock, TimeZone, Utc, MS_PER_DAY};
use serde_json::{json, Value};

/// Europe/Stockholm as the EU rule (see tests/date_conversion.rs, where it is checked against the engine).
struct Stockholm;

fn last_sunday_1am_utc(year: i64, month: i64) -> f64 {
    let last = days_from_civil(year, month + 1, 1) - 1;
    let weekday = (last + 4).rem_euclid(7);
    (last - weekday) as f64 * MS_PER_DAY + 3_600_000.0
}

impl TimeZone for Stockholm {
    fn offset_ms(&self, utc_ms: f64) -> f64 {
        if !utc_ms.is_finite() {
            return 3_600_000.0;
        }
        let (year, ..) = fields_of(utc_ms);
        if year < 1981 {
            return 3_600_000.0;
        }
        let start = last_sunday_1am_utc(year, 3);
        let end = last_sunday_1am_utc(year, if year <= 1995 { 9 } else { 10 });
        if utc_ms >= start && utc_ms < end { 7_200_000.0 } else { 3_600_000.0 }
    }
}

fn slot(v: &Value) -> Option<CalValue> {
    match v {
        Value::Null => None,
        Value::Object(o) => Some(CalValue::Num(num(&o["n"]))),
        Value::String(s) => Some(CalValue::Str(s.clone())),
        other => panic!("not a slot: {other}"),
    }
}

fn opt(x: Option<f64>) -> Value {
    x.map_or(Value::Null, enc)
}

fn run(name: &str, zone: &dyn TimeZone) {
    replay(name, 1e-9, |c| {
        if c.fn_name != "ccr" {
            return None;
        }
        let i = &c.input;
        let mut cal = Calibration::new(Some(2));
        for p in i["points"].as_array().unwrap() {
            cal.add_point(num(&p[0]), num(&p[1]), slot(&p[2]), slot(&p[3]), None);
        }
        let clock = Clock::new(num(&i["now"]), zone);
        let dir = if i["dir"] == "clockwise" { RotationDirection::Clockwise } else { RotationDirection::Anticlockwise };
        let mut a = CircularChartRecorderAxes::new();
        let ok = a.calibrate(&cal, i["start"].as_str(), RotationTime::parse(i["time"].as_str().unwrap()), dir, &clock);
        Some(json!({
            "ok": ok,
            "isCalibrated": a.is_calibrated(),
            "fields": {
                "xChart": enc(a.x_chart), "yChart": enc(a.y_chart), "xPen": enc(a.x_pen), "yPen": enc(a.y_pen),
                "rPen": enc(a.r_pen), "rMax": enc(a.r_max), "rMin": enc(a.r_min), "rMinPx": enc(a.r_min_px),
                "rMaxPx": enc(a.r_max_px), "chartToPenDist": enc(a.chart_to_pen_dist), "thetac0": enc(a.thetac0),
                "penSide": enc(a.pen_side), "thetaStartOffset": enc(a.theta_start_offset), "timeFormat": a.time_format,
                "time0": enc(a.time0), "timeMax": enc(a.time_max), "tStart": opt(a.t_start), "tEnd": opt(a.t_end),
            },
            "startTime": a.get_start_time(),
            "rotationTime": a.get_rotation_time().as_str(),
            "rotationDirection": if a.get_rotation_direction() == RotationDirection::Clockwise { "clockwise" } else { "anticlockwise" },
            "dateFormat": [a.get_initial_date_format(0), a.get_initial_date_format(1)],
            "readings": i["pixels"].as_array().unwrap().iter().map(|p| Value::Array(a.pixel_to_data(num(&p[0]), num(&p[1])).into_iter().map(enc).collect())).collect::<Vec<_>>(),
        }))
    });
}

/// 1e-9 relative: acos and atan2 come from the platform's libm, and acos near +-1 (a point at the end of the pen's
/// reach) turns a last-place difference into about 5e-11 relative (measured on one case). Times compare with the same
/// relative tolerance, about 1.7 s at today's epoch values, so a period an hour off still fails.
#[test]
fn matches_the_typescript_in_utc() {
    run("circular_chart_recorder_utc", &Utc);
}

#[test]
fn matches_the_typescript_in_stockholm() {
    run("circular_chart_recorder_stockholm", &Stockholm);
}
