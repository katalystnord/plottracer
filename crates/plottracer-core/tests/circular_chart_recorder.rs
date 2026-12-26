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
    replay(name, 0.0, |c| {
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
                "xChart": enc(a.center_x), "yChart": enc(a.center_y), "xPen": enc(a.pivot_x), "yPen": enc(a.pivot_y),
                "rPen": enc(a.arm_length), "rMax": enc(a.outer_value), "rMin": enc(a.inner_value), "rMinPx": enc(a.inner_radius_px),
                "rMaxPx": enc(a.outer_radius_px), "chartToPenDist": enc(a.pivot_distance), "thetac0": enc(a.pivot_angle_deg),
                "penSide": enc(a.arc_side), "thetaStartOffset": enc(a.start_turn_deg), "timeFormat": a.time_format,
                "time0": enc(a.clicked_time), "timeMax": enc(a.clicked_time_next_turn), "tStart": opt(a.start), "tEnd": opt(a.end),
            },
            "startTime": a.start_text(),
            "rotationTime": a.turn_period().as_str(),
            "rotationDirection": if a.turn_direction() == RotationDirection::Clockwise { "clockwise" } else { "anticlockwise" },
            "dateFormat": [a.typed_date_format(0), a.typed_date_format(1)],
            "readings": i["pixels"].as_array().unwrap().iter().map(|p| Value::Array(a.pixel_to_data(num(&p[0]), num(&p[1])).into_iter().map(enc).collect())).collect::<Vec<_>>(),
        }))
    });
}

/// Exact, times included: acos and atan2 are V8's fdlibm (`js`). With the platform's acos, a point at the end of the
/// pen's reach (acos near +-1) turned a last-place difference into about 5e-11 relative.
#[test]
fn matches_the_typescript_in_utc() {
    run("circular_chart_recorder_utc", &Utc);
}

#[test]
fn matches_the_typescript_in_stockholm() {
    run("circular_chart_recorder_stockholm", &Stockholm);
}
