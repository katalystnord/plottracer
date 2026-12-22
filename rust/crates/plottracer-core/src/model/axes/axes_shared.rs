//! Rust port of `core/axes/axesShared.ts`: helpers the axes classes have in common: reading a typed calibration
//! value, coercing a pixel argument, and copying metadata so a caller can never reach into an axes object's
//! stored copy.

use super::types::AxesMetadata;
use crate::model::calibration::CalValue;
use crate::model::date_conversion::{Clock, EPOCH_UTC};
use crate::model::input_parser::{InputParser, Parsed};

/// A typed value that parsed as one number (a date counts, as epoch ms).
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedValue {
    pub value: f64,
    pub is_date: bool,
    pub format: Option<String>,
}

/// Parses a calibration value the way every axes type wants it: a single, valid number or date. Lists and
/// anything the input parser refuses give None. `clock` places a bare time on today's date.
pub fn parse_single_value(input: Option<&CalValue>, clock: &Clock) -> Option<ParsedValue> {
    let mut parser = InputParser::new();
    let result = parser.parse(input, clock);
    match result {
        Some(Parsed::Number(value)) if parser.is_valid && !parser.is_array => Some(ParsedValue {
            value,
            is_date: parser.is_date,
            format: if parser.is_date { parser.formatting.clone() } else { None },
        }),
        _ => None,
    }
}

/// As [`parse_single_value`], but a date is refused too. Needs no clock: a date is refused whatever day it is,
/// and whether a bare time parses does not depend on the date it lands on.
pub fn parse_plain_number(input: Option<&CalValue>) -> Option<f64> {
    match parse_single_value(input, &EPOCH_UTC) {
        Some(p) if !p.is_date => Some(p.value),
        _ => None,
    }
}

/// Pixel arguments read through `parseFloat(String(v))` in the TypeScript (older callers passed strings). For a
/// number that is the number itself, except that negative zero becomes zero, which matters where a pixel feeds a
/// signed-zero-sensitive angle.
pub fn to_pixel(v: f64) -> f64 {
    if v == 0.0 { 0.0 } else { v }
}

/// The stored copy shares nothing with the argument (a JSON round trip in the TypeScript); None gives `{}`.
pub fn copy_metadata(obj: Option<&AxesMetadata>) -> AxesMetadata {
    obj.cloned().unwrap_or_default()
}
