//! Rust port of `core/inputParser.ts`: classifies one calibration value as typed by a user or read from a project
//! file: a date (epoch milliseconds plus the format it was written in), a bracketed list (numbers, or date
//! strings), or a single number. A number must be the whole text or nothing; partial readings such as 12 from
//! `12abc` are refused, and nothing is evaluated as arithmetic.

use super::calibration::CalValue;
use super::date_conversion::{get_format_string, parse as parse_date, Clock};
use super::math_functions::js;

/// What one value read as.
#[derive(Debug, Clone, PartialEq)]
pub enum Parsed {
    Number(f64),
    Numbers(Vec<f64>),
    /// A list of date strings, kept as typed (trimmed).
    Dates(Vec<String>),
}

/// The value as a finite number when it converts in full, else None. An empty or blank string must not become 0.
fn whole_number_str(text: &str) -> Option<f64> {
    if js::trim(text).is_empty() {
        return None;
    }
    let n = js::string_to_number(text);
    if n.is_finite() { Some(n) } else { None }
}

fn whole_number(value: &CalValue) -> Option<f64> {
    match value {
        CalValue::Num(n) => {
            if n.is_finite() {
                Some(*n)
            } else {
                None
            }
        }
        CalValue::Str(s) => whole_number_str(s),
    }
}

/// The parser keeps four flags describing the latest input only; instances are reused per axis, as in the
/// TypeScript. (The TypeScript also accepts arbitrary objects; a value here is a number or a text, which is every
/// shape a calibration slot holds.)
#[derive(Debug, Clone, Default)]
pub struct InputParser {
    pub is_valid: bool,
    pub is_date: bool,
    pub formatting: Option<String>,
    pub is_array: bool,
}

impl InputParser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Reads one value; None for absent input or anything refused. The flags are cleared first on every call.
    /// `clock` places a bare time (`12:30`) on today's date in its zone.
    pub fn parse(&mut self, input: Option<&CalValue>, clock: &Clock) -> Option<Parsed> {
        self.is_valid = false;
        self.is_date = false;
        self.formatting = None;
        self.is_array = false;

        let input = input?;
        let text = match input {
            CalValue::Str(s) => Some(js::trim(s)),
            CalValue::Num(_) => None,
        };
        if let Some(t) = text {
            if t.contains('^') {
                return None;
            }
            // Dates first: `10/2` is a date, never a division. (A number's text has no `/` or `:`, so only a
            // string can be one.)
            if let Some(date) = parse_date(t, clock) {
                self.is_valid = true;
                self.is_date = true;
                self.formatting = Some(get_format_string(t));
                return Some(Parsed::Number(date));
            }
            if t.contains('[') && t.contains(']') {
                if let Some(list) = self.read_list(t) {
                    return Some(list);
                }
            }
        }
        let n = match text {
            Some(t) => whole_number_str(t),
            None => whole_number(input),
        }?;
        self.is_valid = true;
        Some(Parsed::Number(n))
    }

    fn read_list(&mut self, text: &str) -> Option<Parsed> {
        let body = text.replacen('[', "", 1).replacen(']', "", 1);
        let pieces: Vec<&str> = body.split(',').collect();
        // A separator in first position does not make a date list.
        let mut chars = text.chars();
        chars.next();
        let rest = chars.as_str();
        if rest.contains('/') || rest.contains(':') {
            let dates: Vec<String> = pieces.iter().map(|p| js::trim(p).to_string()).collect();
            self.is_valid = true;
            self.is_array = true;
            self.is_date = true;
            self.formatting = Some(get_format_string(&dates[0]));
            return Some(Parsed::Dates(dates));
        }
        // A malformed piece is dropped rather than read by prefix.
        let numbers: Vec<f64> = pieces.iter().filter_map(|p| whole_number_str(p)).collect();
        if numbers.is_empty() {
            return None;
        }
        self.is_valid = true;
        self.is_array = true;
        Some(Parsed::Numbers(numbers))
    }
}
