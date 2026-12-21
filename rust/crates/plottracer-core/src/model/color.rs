//! Rust port of `core/color.ts`: a dataset's display color.
//!
//! Red, green, blue and alpha are stored exactly as given: no clamping, rounding or checks. The TypeScript keeps a
//! plain array on purpose, so null, NaN and fractions survive, and a project file's `colorRGB` round-trips whatever
//! it held. `Channel` carries that: a number, JSON null, or absent (`undefined` in the TypeScript, which prints and
//! serializes differently from null).
//!
//! Also home to `js_number_string`, JavaScript's Number-to-String, which the CSS text needs and other modules of
//! this package reuse.

/// One stored channel value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Channel {
    Value(f64),
    /// JSON null, kept as given.
    Null,
    /// No value at all (`undefined`); only `deserialize` of a short array produces it.
    Undefined,
}

impl Channel {
    /// The text `String(v)` gives in JavaScript: numbers in JavaScript's format, `null`, `undefined`.
    pub fn to_js_string(self) -> String {
        match self {
            Channel::Value(x) => js_number_string(x),
            Channel::Null => "null".into(),
            Channel::Undefined => "undefined".into(),
        }
    }
}

impl From<f64> for Channel {
    fn from(x: f64) -> Self {
        Channel::Value(x)
    }
}

/// Channel defaults, red to alpha, used only where an argument is absent.
const DEFAULTS: [f64; 4] = [0.0, 0.0, 0.0, 255.0];

#[derive(Debug, Clone, PartialEq)]
pub struct Color {
    channels: [Channel; 4],
}

impl Default for Color {
    /// `new Color()`: opaque black.
    fn default() -> Self {
        Color::from_channels([Channel::Undefined; 4])
    }
}

impl Color {
    /// Four plain numbers, the common case.
    pub fn rgba(r: f64, g: f64, b: f64, a: f64) -> Self {
        Color { channels: [Channel::Value(r), Channel::Value(g), Channel::Value(b), Channel::Value(a)] }
    }

    /// The TypeScript constructor: an `Undefined` argument takes its default (0, 0, 0, 255); null is kept.
    pub fn from_channels(given: [Channel; 4]) -> Self {
        let mut channels = given;
        for (i, c) in channels.iter_mut().enumerate() {
            if *c == Channel::Undefined {
                *c = Channel::Value(DEFAULTS[i]);
            }
        }
        Color { channels }
    }

    /// `rgb(r, g, b)` with JavaScript's number text.
    pub fn to_rgb_string(&self) -> String {
        css_function("rgb", &self.channels[..3])
    }

    /// `rgba(r, g, b, a)` with JavaScript's number text.
    pub fn to_rgba_string(&self) -> String {
        css_function("rgba", &self.channels)
    }

    pub fn serialize(&self) -> [Channel; 4] {
        self.channels
    }

    pub fn get_rgb(&self) -> [Channel; 3] {
        [self.channels[0], self.channels[1], self.channels[2]]
    }

    /// Overwrites all four channels; a missing element is stored as `Undefined` (no default applied).
    pub fn deserialize(&mut self, data: &[Channel]) {
        for i in 0..4 {
            self.channels[i] = data.get(i).copied().unwrap_or(Channel::Undefined);
        }
    }
}

/// CSS functional notation, `name(v1, v2, ...)`. Each value is spelled out the way `String()` would, so null and
/// absent values read as `null` and `undefined` rather than as empty text.
fn css_function(name: &str, values: &[Channel]) -> String {
    let parts: Vec<String> = values.iter().map(|c| c.to_js_string()).collect();
    format!("{name}({})", parts.join(", "))
}

/// JavaScript's Number-to-String (ECMAScript Number::toString with radix 10): the shortest digits that round-trip,
/// plain notation for decimal exponents from -6 to 20, exponent notation (`1e+21`, `1.5e-7`) outside that.
pub fn js_number_string(x: f64) -> String {
    if x.is_nan() {
        return "NaN".into();
    }
    if x == 0.0 {
        return "0".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "Infinity".into() } else { "-Infinity".into() };
    }
    if x < 0.0 {
        return format!("-{}", js_number_string(-x));
    }
    // Rust's `{:e}` is the shortest round-trip form too, as `d.ddde<exp>`.
    let sci = format!("{x:e}");
    let (mantissa, exp) = sci.split_once('e').expect("LowerExp always has an exponent");
    let mut digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    let n = exp.parse::<i64>().expect("integer exponent") + 1;
    // ECMAScript breaks a tie between two equally close shortest forms toward the EVEN last digit; Rust does not
    // promise to. A tie means the exact value has exactly one more digit, a 5, so it can only arise at 15 or more
    // digits, where the spacing of doubles reaches the last decimal place.
    if digits.len() >= 15 {
        if let Some(even) = even_tie_break(x, &digits, n) {
            digits = even;
        }
    }
    let k = digits.len() as i64;
    if k <= n && n <= 21 {
        format!("{digits}{}", "0".repeat((n - k) as usize))
    } else if 0 < n && n <= 21 {
        format!("{}.{}", &digits[..n as usize], &digits[n as usize..])
    } else if -6 < n && n <= 0 {
        format!("0.{}{digits}", "0".repeat((-n) as usize))
    } else {
        let e = n - 1;
        let sign = if e < 0 { '-' } else { '+' };
        if k == 1 {
            format!("{digits}e{sign}{}", e.abs())
        } else {
            format!("{}.{}e{sign}{}", &digits[..1], &digits[1..], e.abs())
        }
    }
}

/// When `x` lies exactly halfway between two `digits.len()`-digit decimals, the one ending in an even digit.
fn even_tie_break(x: f64, digits: &str, n: i64) -> Option<String> {
    let k = digits.len();
    // Every double's exact decimal expansion has fewer than 800 significant digits.
    let exact = format!("{x:.800e}");
    let (mantissa, exp) = exact.split_once('e')?;
    if exp.parse::<i64>().ok()? + 1 != n {
        return None;
    }
    let all: Vec<u8> = mantissa.bytes().filter(|c| *c != b'.').collect();
    if all.len() <= k || all[k] != b'5' || all[k + 1..].iter().any(|c| *c != b'0') {
        return None;
    }
    let mut trunc = all[..k].to_vec();
    if (trunc[k - 1] - b'0') % 2 == 0 {
        return String::from_utf8(trunc).ok();
    }
    // Round the truncation up by one in the last place; a carry out of the first digit changes the exponent, and
    // then the shortest form Rust gave is kept.
    let mut i = k;
    while i > 0 {
        i -= 1;
        if trunc[i] == b'9' {
            trunc[i] = b'0';
        } else {
            trunc[i] += 1;
            return String::from_utf8(trunc).ok();
        }
    }
    None
}
