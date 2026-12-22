//! Rust port of `core/dateConversion.ts`: date and time text typed as an axis calibration value (`2024/01/01`,
//! `12:30`, ...) to epoch milliseconds and back, in a small token format (`yyyy/mm/dd hh:ii:ss` and relatives),
//! plus inference of the format a typed string was written in. Calendar arithmetic is UTC, proleptic Gregorian,
//! with astronomical year numbering (year 0 exists, two-digit years are literal).
//!
//! The TypeScript reads two things from its host that a library must not reach for silently:
//!
//! * **The local time zone.** A bare time (`12:30`) is placed on *today's local* calendar date, and the circular
//!   chart recorder adds a week on the local calendar. Here the caller supplies a [`TimeZone`] (the offset in
//!   effect at an instant) and a [`Clock`] (now, in that zone). [`Utc`] is provided; any other zone is the
//!   caller's rule, so no zone database is built in.
//! * **The locale's month names** for `mmmm` / `mmm`. The caller passes [`MonthNames`]; [`MonthNames::ENGLISH`]
//!   is what the app prints under an English locale.
//!
//! The date arithmetic follows ECMAScript's Date algorithms (MakeDay, MakeTime, MakeDate, TimeClip, LocalTime,
//! UTC) to the millisecond, including V8's year range and its reading of a local time that a clock change skips or
//! repeats.

use super::math_functions::js;

pub const MS_PER_DAY: f64 = 86_400_000.0;

/// The rule for a time zone: the offset, in milliseconds, to add to a UTC instant to get the local wall-clock
/// time in effect at that instant (Europe/Stockholm gives 3_600_000 in winter and 7_200_000 in summer).
pub trait TimeZone {
    fn offset_ms(&self, utc_ms: f64) -> f64;
}

/// Coordinated Universal Time: offset zero at every instant.
#[derive(Debug, Clone, Copy, Default)]
pub struct Utc;

impl TimeZone for Utc {
    fn offset_ms(&self, _utc_ms: f64) -> f64 {
        0.0
    }
}

/// The current instant and the zone it is read in: what the TypeScript takes from `new Date()`.
#[derive(Clone, Copy)]
pub struct Clock<'a> {
    pub now_ms: f64,
    pub zone: &'a dyn TimeZone,
}

impl<'a> Clock<'a> {
    pub fn new(now_ms: f64, zone: &'a dyn TimeZone) -> Self {
        Clock { now_ms, zone }
    }

    /// The system's current time, read in `zone`.
    pub fn system(zone: &'a dyn TimeZone) -> Self {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as f64)
            .unwrap_or(0.0);
        Clock { now_ms: now, zone }
    }
}

/// A fixed clock (the epoch, UTC) for callers whose result cannot depend on the date: a caller that refuses dates
/// anyway, where only whether the text parses matters, and a bare time always parses whatever today is.
pub const EPOCH_UTC: Clock<'static> = Clock { now_ms: 0.0, zone: &Utc };

// ECMAScript's date algorithms.

/// TimeClip: NaN outside +-8.64e15 ms, else the value truncated to whole milliseconds (with no negative zero).
pub fn time_clip(t: f64) -> f64 {
    if !t.is_finite() || t.abs() > 8.64e15 {
        return f64::NAN;
    }
    t.trunc() + 0.0
}

/// Days since the epoch of a proleptic Gregorian date (month 1..12).
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The proleptic Gregorian date (year, month 1..12, day) of a day count since the epoch.
pub fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// MakeDay with V8's limits (years within +-1,000,000, months within +-10,000,000; else NaN). `month0` is 0-based.
pub fn make_day(year: f64, month0: f64, date: f64) -> f64 {
    if !((-1_000_000.0..=1_000_000.0).contains(&year) && (-10_000_000.0..=10_000_000.0).contains(&month0) && date.is_finite()) {
        return f64::NAN;
    }
    let mut y = year.trunc() as i64;
    let mut m = month0.trunc() as i64;
    y += m / 12;
    m %= 12;
    if m < 0 {
        m += 12;
        y -= 1;
    }
    days_from_civil(y, m + 1, 1) as f64 + date.trunc() - 1.0
}

/// MakeTime: NaN unless every part is finite; each part truncated.
pub fn make_time(h: f64, m: f64, s: f64, ms: f64) -> f64 {
    if !(h.is_finite() && m.is_finite() && s.is_finite() && ms.is_finite()) {
        return f64::NAN;
    }
    h.trunc() * 3_600_000.0 + m.trunc() * 60_000.0 + s.trunc() * 1000.0 + ms.trunc()
}

/// MakeDate.
pub fn make_date(day: f64, time: f64) -> f64 {
    let t = day * MS_PER_DAY + time;
    if t.is_finite() { t } else { f64::NAN }
}

/// The calendar fields of a (finite) time value: (year, month 0..11, day 1..31, hour, minute, second, ms).
pub fn fields_of(t: f64) -> (i64, i64, i64, i64, i64, i64, i64) {
    let day = (t / MS_PER_DAY).floor();
    let within = (t - day * MS_PER_DAY) as i64;
    let (y, m, d) = civil_from_days(day as i64);
    (y, m - 1, d, within / 3_600_000, within / 60_000 % 60, within / 1000 % 60, within % 1000)
}

/// LocalTime(t): the wall-clock time value in `zone` at the instant `t`.
pub fn local_time(zone: &dyn TimeZone, t: f64) -> f64 {
    t + zone.offset_ms(t)
}

/// UTC(t): the instant at which `zone`'s wall clock reads `local`. A time the clock repeats (autumn) is the
/// earlier of the two instants; a time it skips (spring) is read with the offset in effect before the change.
/// These are ECMAScript's rules, and what V8 asks ICU for. Assumes no two offset changes within two days of
/// each other, which holds for every real zone.
pub fn utc_from_local(zone: &dyn TimeZone, local: f64) -> f64 {
    if !local.is_finite() {
        return f64::NAN;
    }
    let before = zone.offset_ms(local - MS_PER_DAY);
    let after = zone.offset_ms(local + MS_PER_DAY);
    let mut candidates = [local - before, local - after];
    candidates.sort_by(|a, b| a.partial_cmp(b).unwrap());
    for u in candidates {
        if u + zone.offset_ms(u) == local {
            return u;
        }
    }
    local - before
}

/// `d = new Date(t); d.setDate(d.getDate() + days); d.getTime()`: the same wall-clock time `days` calendar days
/// later in `zone`, NaN where JavaScript's would be (an invalid or out-of-range time).
pub fn add_local_days(zone: &dyn TimeZone, t: f64, days: f64) -> f64 {
    let t = time_clip(t);
    if t.is_nan() {
        return f64::NAN;
    }
    let local = local_time(zone, t);
    let (y, m0, d, ..) = fields_of(local);
    let day = (local / MS_PER_DAY).floor();
    let within = local - day * MS_PER_DAY;
    let new_date = make_date(make_day(y as f64, m0 as f64, d as f64 + days), within);
    time_clip(utc_from_local(zone, new_date))
}

// The module itself.

/// Every single `/`, space or `:` splits; adjacent separators leave an empty field.
fn split_fields(text: &str) -> Vec<&str> {
    text.split(['/', ' ', ':']).collect()
}

/// Longest leading base-10 integer (optional whitespace and sign), or None: the regex `^\s*([+-]?\d+)`.
fn leading_int(field: &str) -> Option<f64> {
    let t = field.trim_start_matches(js::is_space);
    let b = t.as_bytes();
    let start = usize::from(matches!(b.first(), Some(b'+') | Some(b'-')));
    let end = start + b[start..].iter().take_while(|c| c.is_ascii_digit()).count();
    if end == start {
        return None;
    }
    Some(js::string_to_number(&t[..end]))
}

/// Longest leading decimal number, or None when none can be read.
fn leading_decimal(field: &str) -> Option<f64> {
    let v = js::parse_float(field);
    if v.is_nan() { None } else { Some(v) }
}

fn days_in_month(year: f64, month: f64) -> f64 {
    if month == 2.0 {
        let leap = (year % 4.0 == 0.0 && year % 100.0 != 0.0) || year % 400.0 == 0.0;
        return if leap { 29.0 } else { 28.0 };
    }
    if [4.0, 6.0, 9.0, 11.0].contains(&month) { 30.0 } else { 31.0 }
}

/// Milliseconds carried by a seconds field. Only text with a `.` and a positive fractional part contributes, read
/// from the digits after the first `.`. Testing the fractional part against zero (rather than a 0.001 threshold)
/// keeps a `.001` fraction for every whole second.
fn millis_of(field: &str, seconds: f64) -> f64 {
    let Some(dot) = field.find('.') else { return 0.0 };
    if !(seconds - seconds.trunc() > 0.0) {
        return 0.0;
    }
    let rest = field[dot + 1..].split('.').next().unwrap_or("");
    let frac = js::parse_float(&format!(".{rest}"));
    if frac.is_nan() { 0.0 } else { (frac * 1000.0).trunc() }
}

/// Epoch milliseconds for a UTC calendar instant, or None when out of range. (The TypeScript uses
/// `setUTCFullYear`, avoiding `Date.UTC`'s mapping of years 0..99 onto the 1900s; this is the same arithmetic.)
fn utc_instant(y: f64, mo: f64, d: f64, h: f64, mi: f64, s: f64, ms: f64) -> Option<f64> {
    let date = time_clip(make_date(make_day(y, mo - 1.0, d), 0.0));
    if date.is_nan() {
        return None;
    }
    let day = (date / MS_PER_DAY).floor();
    let t = time_clip(make_date(day, make_time(h, mi, s, ms)));
    if t.is_nan() { None } else { Some(t) }
}

/// Epoch milliseconds (UTC) for a typed date or time, or None. Never panics. A bare time is placed on today's
/// calendar date in the clock's zone (the inherited model).
pub fn parse(text: &str, clock: &Clock) -> Option<f64> {
    let is_date_form = text.contains('/');
    // A bare number is never a date: a separator is required.
    if !is_date_form && !text.contains(':') {
        return None;
    }
    let fields = split_fields(text);
    if fields.len() > 6 {
        return None;
    }

    let (year, month, day, time_fields): (f64, f64, f64, &[&str]) = if is_date_form {
        let y = leading_int(fields[0]);
        let mo = leading_int(fields[1]);
        let d = if fields.len() > 2 { leading_int(fields[2]) } else { Some(1.0) };
        (y?, mo?, d?, &fields[3.min(fields.len())..])
    } else {
        let now = time_clip(clock.now_ms);
        let (y, m0, d, ..) = fields_of(local_time(clock.zone, now));
        (y as f64, (m0 + 1) as f64, d as f64, &fields[..3.min(fields.len())])
    };

    let hour = if !time_fields.is_empty() { leading_int(time_fields[0])? } else { 0.0 };
    let minute = if time_fields.len() > 1 { leading_int(time_fields[1])? } else { 0.0 };
    let mut second = 0.0;
    let mut millis = 0.0;
    if time_fields.len() > 2 {
        let raw = leading_decimal(time_fields[2])?;
        second = raw.trunc();
        millis = millis_of(time_fields[2], raw);
    }

    if !(1.0..=12.0).contains(&month) {
        return None;
    }
    if day < 1.0 || day > days_in_month(year, month) {
        return None;
    }
    if !(0.0..=23.0).contains(&hour) || !(0.0..=59.0).contains(&minute) {
        return None;
    }
    if !(0.0..=59.0).contains(&second) {
        return None;
    }
    utc_instant(year, month, day, hour, minute, second, millis)
}

/// The format string that would print `date_string` back in the same shape.
pub fn get_format_string(date_string: &str) -> String {
    let n = split_fields(date_string).len();
    let has_date = date_string.contains('/');
    let mut out = String::from(if has_date { "yyyy" } else { "hh" });
    if n >= 2 {
        out += if has_date { "/mm" } else { ":ii" };
    }
    if n >= 3 {
        out += if has_date { "/dd" } else { ":ss" };
    }
    if n >= 4 {
        out += " hh";
    }
    if n >= 5 {
        out += ":ii";
    }
    if n == 6 {
        out += ":ss";
    }
    out
}

/// Rounding step in ms, chosen from lowercase letters anywhere in the raw format, finest first. Uppercase never
/// counts, so uppercase formats truncate.
fn granularity(format: &str) -> f64 {
    if format.contains("frac") {
        1.0
    } else if format.contains('s') {
        1000.0
    } else if format.contains('i') {
        60_000.0
    } else if format.contains('h') {
        3_600_000.0
    } else if format.contains('d') {
        86_400_000.0
    } else {
        1.0
    }
}

/// Month names for `mmmm` (long) and `mmm` (short): the host locale's in the TypeScript, the caller's here.
#[derive(Debug, Clone, Copy)]
pub struct MonthNames<'a> {
    pub long: [&'a str; 12],
    pub short: [&'a str; 12],
}

impl MonthNames<'static> {
    /// What `toLocaleString` prints under an English (en-US) locale.
    pub const ENGLISH: MonthNames<'static> = MonthNames {
        long: [
            "January", "February", "March", "April", "May", "June", "July", "August", "September", "October",
            "November", "December",
        ],
        short: ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"],
    };
}

/// `('0' + v).slice(-2)` and `('00' + v).slice(-3)`, for a field that may be NaN (an invalid date).
fn pad(v: Option<i64>, width: usize) -> String {
    let text = match v {
        Some(v) => format!("{}{v}", "0".repeat(width - 1)),
        None => format!("{}NaN", "0".repeat(width - 1)),
    };
    let chars: Vec<char> = text.chars().collect();
    chars[chars.len().saturating_sub(width)..].iter().collect()
}

/// Renders epoch milliseconds (UTC) according to a token format string. The zone cannot shift it: every field,
/// month names included, is read in UTC.
pub fn format_date_number(date_number: f64, format_string: &str, names: &MonthNames) -> String {
    // Whole milliseconds the way a Date stores them, then rounded half up to the format's finest field so the
    // rounding carries into coarser fields.
    let step = granularity(format_string);
    let whole = time_clip(date_number);
    let t = time_clip(step * js::round(whole / step));
    let f = if t.is_nan() { None } else { Some(fields_of(t)) };

    // Each replacement touches only the first occurrence, in this fixed order.
    let mut out = format_string.to_string();
    let case_folds = [
        ("YYYY", "yyyy"), ("YY", "yy"), ("MMMM", "mmmm"), ("MMM", "mmm"), ("MM", "mm"), ("DD", "dd"), ("HH", "hh"),
        ("II", "ii"), ("SS", "ss"), (".FRAC", ".frac"),
    ];
    for (upper, lower) in case_folds {
        out = out.replacen(upper, lower, 1);
    }
    let month_name = |long: bool| match f {
        Some((_, m, ..)) => (if long { names.long } else { names.short })[m as usize].to_string(),
        None => "Invalid Date".to_string(),
    };
    let fill: [(&str, Box<dyn Fn() -> String + '_>); 10] = [
        ("yyyy", Box::new(|| f.map_or("NaN".into(), |f| f.0.to_string()))),
        (
            "yy",
            Box::new(|| match f {
                Some(f) => {
                    let rem = f.0 % 100;
                    format!("{}{rem}", if rem < 10 { "0" } else { "" })
                }
                None => "NaN".into(),
            }),
        ),
        ("mmmm", Box::new(|| month_name(true))),
        ("mmm", Box::new(|| month_name(false))),
        ("mm", Box::new(|| pad(f.map(|f| f.1 + 1), 2))),
        ("dd", Box::new(|| pad(f.map(|f| f.2), 2))),
        ("hh", Box::new(|| pad(f.map(|f| f.3), 2))),
        ("ii", Box::new(|| pad(f.map(|f| f.4), 2))),
        ("ss.frac", Box::new(|| format!("{}.{}", pad(f.map(|f| f.5), 2), pad(f.map(|f| f.6), 3)))),
        ("ss", Box::new(|| pad(f.map(|f| f.5), 2))),
    ];
    for (token, value) in fill.iter() {
        if let Some(at) = out.find(token) {
            out = format!("{}{}{}", &out[..at], value(), &out[at + token.len()..]);
        }
    }
    out
}
