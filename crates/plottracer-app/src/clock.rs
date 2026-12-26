//! The time as this computer shows it: a project's file times, and a clock time typed as an axis value, are local.

use plottracer_core::model::date_conversion::{Clock, TimeZone};

#[derive(Debug, Clone, Copy)]
pub struct LocalZone;

pub static LOCAL: LocalZone = LocalZone;

impl TimeZone for LocalZone {
    fn offset_ms(&self, utc_ms: f64) -> f64 {
        use chrono::{Local, Offset, TimeZone as _};
        if !utc_ms.is_finite() {
            return 0.0;
        }
        let at = Local.timestamp_millis_opt(utc_ms as i64).single();
        at.map_or(0.0, |t| f64::from(t.offset().fix().local_minus_utc()) * 1000.0)
    }
}

pub fn now() -> Clock<'static> {
    Clock::system(&LOCAL)
}

/// `new Date().toISOString()`: when a project was saved.
pub fn iso_now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_no_calendar_holds_has_no_offset_and_no_panic() {
        for t in [f64::NAN, f64::INFINITY, 1e300, -1e300] {
            assert_eq!(LOCAL.offset_ms(t), 0.0);
        }
        assert!(LOCAL.offset_ms(1.7e12).abs() <= 14.0 * 3_600_000.0);
    }

    #[test]
    fn the_stamp_reads_as_a_javascript_date() {
        let s = iso_now();
        assert_eq!((s.len(), s.as_bytes()[10], s.as_bytes()[19], s.as_bytes()[23]), (24, b'T', b'.', b'Z'), "{s}");
    }
}
