//! Degrees, minutes and seconds as they are written on maps and dials: 12°30'15", 45° 30′ N, 7 deg 5.5'. The value
//! is the decimal degrees; south and west are negative.

/// The decimal degrees of a text that names its degrees, or None for any other text.
pub fn parse_degrees(text: &str) -> Option<f64> {
    let mut t = text.trim();
    let mut sign = 1.0;
    if let Some(rest) = t.strip_prefix(['-', '\u{2212}']) {
        (sign, t) = (-1.0, rest);
    } else if let Some(rest) = t.strip_prefix('+') {
        t = rest;
    }
    // a side of the world stands before or after; with a sign as well the text says two things
    let side = |c: char| match c.to_ascii_uppercase() {
        'N' | 'E' => Some(1.0),
        'S' | 'W' => Some(-1.0),
        _ => None,
    };
    let signed = t.len() != text.trim().len();
    let named = t.chars().next_back().and_then(side).map(|s| (s, &t[..t.len() - 1])).or_else(|| t.chars().next().and_then(side).map(|s| (s, &t[1..])));
    if let Some((s, rest)) = named {
        if signed {
            return None;
        }
        (sign, t) = (s, rest.trim());
    }
    let (degrees, rest) = part(t, &["\u{b0}", "\u{ba}", "\u{2da}", "degrees", "degree", "deg", "d"])?;
    // "2D" is a name; the letter alone stands for degrees where minutes follow
    if rest.is_none_or(str::is_empty) && t.ends_with(['d', 'D']) {
        return None;
    }
    let Some(rest) = rest.filter(|r| !r.is_empty()) else { return Some(sign * degrees) };
    let (minutes, rest) = part(rest, &["'", "\u{2032}", "\u{2019}"])?;
    let seconds = rest.unwrap_or_default();
    // two strokes in a row are the mark of seconds
    if seconds.starts_with(['\'', '\u{2032}', '\u{2019}']) || minutes >= 60.0 || degrees.fract() != 0.0 {
        return None;
    }
    if seconds.is_empty() {
        return Some(sign * (degrees + minutes / 60.0));
    }
    let (seconds, rest) = part(seconds, &["''", "\"", "\u{2033}", "\u{201d}", "\u{2032}\u{2032}"])?;
    // only the last part has decimals
    (minutes.fract() == 0.0 && seconds < 60.0 && rest.is_none_or(str::is_empty)).then_some(sign * (degrees + minutes / 60.0 + seconds / 3600.0))
}

/// A number without a sign and the mark that has to follow it; then what is left.
fn part<'a>(t: &'a str, marks: &[&str]) -> Option<(f64, Option<&'a str>)> {
    let end = t.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ',')).unwrap_or(t.len());
    // 1,080 is a thousand to some and one to others: not for this reader to say
    if t[..end].split_once(',').is_some_and(|(whole, after)| after.len() == 3 && whole.trim_start_matches('0') != "") {
        return None;
    }
    let v: f64 = t[..end].replace(',', ".").parse().ok()?;
    let rest = t[end..].trim_start();
    let low = rest.to_ascii_lowercase();
    let mark = marks.iter().find(|m| low.starts_with(**m))?;
    Some((v, Some(rest[mark.len()..].trim_start())))
}

#[cfg(test)]
mod tests {
    use super::parse_degrees;

    #[test]
    fn degrees_minutes_and_seconds_are_read_as_written() {
        for (text, want) in [
            ("12\u{b0}30'15\"", 12.0 + 30.0 / 60.0 + 15.0 / 3600.0),
            ("12\u{b0} 30\u{2032} 15\u{2033}", 12.504166666666666),
            ("12\u{b0}30'15''", 12.504166666666666),
            ("45\u{b0}", 45.0),
            ("45.5\u{b0}", 45.5),
            ("45,5\u{b0}", 45.5),
            ("-12\u{b0}30'", -12.5),
            ("\u{2212}12\u{b0}30'", -12.5),
            ("12\u{b0}30'S", -12.5),
            ("12\u{b0} 30' N", 12.5),
            ("W 7\u{b0}30'", -7.5),
            ("120\u{b0}E", 120.0),
            ("7 deg 5.5'", 7.0 + 5.5 / 60.0),
            ("7d 30' 36\"", 7.51),
            ("0\u{b0}30'W", -0.5),
            ("0,125\u{b0}", 0.125),
        ] {
            let got = parse_degrees(text).unwrap_or(f64::NAN);
            assert!((got - want).abs() < 1e-12, "{text}: {got}, not {want}");
        }
    }

    #[test]
    fn what_does_not_name_its_degrees_or_goes_past_sixty_is_not_one() {
        for text in ["", "12", "30'", "12 30 15", "12:30", "12\u{b0}60'", "12\u{b0}30'60\"", "12.5\u{b0}30'", "12\u{b0}30.5'10\"", "12\u{b0}30\"", "-12\u{b0}S", "S", "\u{b0}", "12\u{b0}30", "12\u{b0}C", "12 dogs", "12\u{b0}30'15\"7", "2020/01/01", "1e5", "NaN\u{b0}", "2D", "3d", "1,08,0\u{b0}", "1,080\u{b0}"] {
            assert_eq!(parse_degrees(text), None, "{text}");
        }
    }
}
