mod common;
use common::*;
use plottracer_core::model::date_conversion::*;
use serde_json::{json, Value};

/// Europe/Stockholm as the European Union's rule (CET, CEST from 01:00 UTC on the last Sunday of March to 01:00
/// UTC on the last Sunday of October; September until 1995), in force there since 1981. Earlier years are read
/// as plain CET, which is right back to 1917 and is all the generated cases need; the `js.localFields` cases
/// check this rule against the engine's own zone database.
struct Stockholm;

fn last_sunday_1am_utc(year: i64, month: i64) -> f64 {
    let last = days_from_civil(year, month + 1, 1) - 1;
    let weekday = (last + 4).rem_euclid(7); // 1970-01-01 was a Thursday; 0 is Sunday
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

fn opt(x: Option<f64>) -> Value {
    x.map_or(Value::Null, enc)
}

fn run(name: &str, zone: &dyn TimeZone) {
    replay(name, 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "parse" => {
                let clock = Clock::new(num(&i["now"]), zone);
                opt(parse(i["text"].as_str().unwrap(), &clock))
            }
            "getFormatString" => json!(get_format_string(i[0].as_str().unwrap())),
            "formatDateNumber" => json!(format_date_number(num(&i[0]), i[1].as_str().unwrap(), &MonthNames::ENGLISH)),
            "js.localFields" => {
                let t = num(&i[0]);
                let (y, m, d, h, mi, s, ms) = fields_of(local_time(zone, t));
                json!([y, m, d, h, mi, s, ms])
            }
            "js.setDate" => enc(add_local_days(zone, num(&i[0]), num(&i[1]))),
            _ => return None,
        })
    });
}

/// Exact: every output is an integer count of milliseconds or a string.
#[test]
fn matches_the_typescript_in_utc() {
    run("date_conversion_utc", &Utc);
}

#[test]
fn matches_the_typescript_in_stockholm() {
    run("date_conversion_stockholm", &Stockholm);
}
