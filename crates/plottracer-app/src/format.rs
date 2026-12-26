//! How a number LOOKS (`ui/src/format.ts`), never what it is: a value editor is seeded from the whole number.

use plottracer_core::algorithms::curve_fit::{js_to_exponential, js_to_precision};
use plottracer_core::model::math_functions::js;

fn without_zeros(s: &str) -> &str {
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.') } else { s }
}

/// A table's number: six significant figures at most, plain between 0.0001 and a billion, else `2.5E-7`.
pub fn fmt_value(n: f64) -> String {
    if !n.is_finite() {
        return "-".into();
    }
    if n == 0.0 {
        return if n.is_sign_negative() { "-0".into() } else { "0".into() };
    }
    let a = n.abs();
    if !(1e-4..1e9).contains(&a) {
        let s = js_to_exponential(n, 5);
        let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
        return format!("{}E{}", without_zeros(m), e.trim_start_matches('+'));
    }
    let s = js_to_precision(n, 6);
    match s.split_once('e') {
        // six figures of a larger whole number: the rest are zeros, not an exponent
        Some(_) => js::number_to_string(s.parse().unwrap_or(n)),
        None => without_zeros(&s).to_string(),
    }
}

/// What a value editor opens with: every digit, so opening and closing one changes nothing.
pub fn edit_seed(n: f64) -> String {
    if n.is_finite() { js::number_to_string(n) } else { String::new() }
}

/// `[brackets]`: this number was typed by the user, not read off the figure.
pub fn value_text(display: String, supplied: bool) -> String {
    if supplied { format!("[{display}]") } else { display }
}

pub fn rgb_to_hex(c: [f64; 3]) -> String {
    let v = c.map(|v| v.round().clamp(0.0, 255.0) as u8);
    format!("#{:02x}{:02x}{:02x}", v[0], v[1], v[2])
}

/// A whole `#rrggbb`, or nothing.
pub fn hex_to_rgb(s: &str) -> Option<[f64; 3]> {
    let h = s.trim().strip_prefix('#')?;
    if h.len() != 6 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some([(v >> 16 & 255) as f64, (v >> 8 & 255) as f64, (v & 255) as f64])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each expected text was printed by Node 24 running `ui/src/format.ts`'s own formatters.
    #[test]
    fn numbers_read_as_in_the_web_app() {
        for (n, s) in [
            (0.0, "0"),
            (12.17, "12.17"),
            (3213.0, "3213"),
            (0.00042, "0.00042"),
            (2.5e-7, "2.5E-7"),
            (0.5001234, "0.500123"),
            (1234567.0, "1234570"),
            (999999999.0, "1000000000"),
            (1e9, "1E9"),
            (-1.23456789e12, "-1.23457E12"),
            (2.22044604925e-15, "2.22045E-15"),
            (1000005.0, "1000010"),
            (0.0001, "0.0001"),
            (f64::NAN, "-"),
            (f64::INFINITY, "-"),
        ] {
            assert_eq!(fmt_value(n), s, "{n}");
        }
    }

    #[test]
    fn an_editor_opens_with_every_digit() {
        assert_eq!(edit_seed(0.00042), "0.00042");
        assert_eq!(edit_seed(2.5e-7), "2.5e-7");
        assert_eq!(edit_seed(f64::NAN), "");
    }

    #[test]
    fn only_a_whole_hex_color_is_one() {
        assert_eq!(hex_to_rgb("#1f77b4"), Some([31.0, 119.0, 180.0]));
        assert_eq!(hex_to_rgb("#1f7"), None);
        assert_eq!(hex_to_rgb("1f77b4"), None);
        assert_eq!(rgb_to_hex([31.0, 119.0, 180.0]), "#1f77b4");
    }
}
