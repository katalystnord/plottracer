//! Rust port of `core/mathFunctions.ts`: small pure numeric helpers shared by the axes classes, the pie tools and
//! the calibration preview (a full-turn angle, 2-D distances, 2x2 matrix algebra, circle and ellipse fitting, an
//! angle normalizer and a scale-free measure of how parallel two directions are).
//!
//! Also holds [`js`], the handful of JavaScript number and string semantics the ported `core/` modules lean on
//! (`Math.hypot`, `Math.round`, `Number(text)`, `parseFloat`, `String(number)`, `trim`), so a port reproduces the
//! TypeScript's numbers bit for bit instead of approximately.

use std::f64::consts::PI;

const TWO_PI: f64 = 2.0 * PI;

/// JavaScript semantics the TypeScript depends on, reproduced exactly.
pub mod js {
    /// V8's `Math.atan2`, `sin`, `cos`, `log10`, `log`, `exp`, `acos` and `pow`, to the bit (see the module they live in).
    pub use crate::algorithms::find_lines::geom::js::{acos, atan2, cos, exp, ln, log10, pow, sin};

    /// `Math.hypot(a, b)` as V8 computes it: normalized by the larger magnitude, summed with Kahan compensation.
    /// Not `f64::hypot`, which rounds differently in the last place; the axes compare distances for equality.
    pub fn hypot(a: f64, b: f64) -> f64 {
        hypot_n(&[a, b])
    }

    /// `Math.hypot(...values)` for any number of arguments (V8's algorithm).
    pub fn hypot_n(values: &[f64]) -> f64 {
        let mut max = 0.0f64;
        let mut nan = false;
        for &v in values {
            if v.is_nan() {
                nan = true;
            } else if v.abs() > max {
                max = v.abs();
            }
        }
        if max == f64::INFINITY {
            return f64::INFINITY;
        }
        if nan {
            return f64::NAN;
        }
        if max == 0.0 {
            return 0.0;
        }
        let mut sum = 0.0f64;
        let mut compensation = 0.0f64;
        for &v in values {
            let n = v.abs() / max;
            let summand = n * n - compensation;
            let preliminary = sum + summand;
            compensation = (preliminary - sum) - summand;
            sum = preliminary;
        }
        sum.sqrt() * max
    }

    /// `Math.round`: to the nearest integer, ties toward positive infinity, signed zero kept (`-0.4` gives `-0`).
    pub fn round(x: f64) -> f64 {
        if !x.is_finite() || x == 0.0 {
            return x;
        }
        let f = x.floor();
        let r = if x - f >= 0.5 { f + 1.0 } else { f };
        if r == 0.0 && x < 0.0 { -0.0 } else { r }
    }

    /// `Math.trunc`.
    pub fn trunc(x: f64) -> f64 {
        x.trunc()
    }

    /// `Math.sign`.
    pub fn sign(x: f64) -> f64 {
        if x.is_nan() || x == 0.0 {
            x
        } else if x > 0.0 {
            1.0
        } else {
            -1.0
        }
    }

    /// Whitespace as `String.prototype.trim` and the regex `\s` see it (WhiteSpace plus LineTerminator). Differs
    /// from `char::is_whitespace`: U+FEFF counts, U+0085 does not.
    pub fn is_space(c: char) -> bool {
        matches!(
            c,
            '\u{9}' | '\u{a}' | '\u{b}' | '\u{c}' | '\u{d}' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
                ..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
        )
    }

    /// `String.prototype.trim`.
    pub fn trim(s: &str) -> &str {
        s.trim_matches(is_space)
    }

    /// Length in bytes of the longest prefix of `s` that is an unsigned StrDecimalLiteral body
    /// (`digits [. digits?] | . digits`, then an optional exponent that has digits), or 0.
    fn decimal_prefix(s: &[u8]) -> usize {
        let digits = |from: usize| -> usize {
            let mut i = from;
            while i < s.len() && s[i].is_ascii_digit() {
                i += 1;
            }
            i
        };
        let int_end = digits(0);
        let mut end;
        if int_end > 0 {
            end = int_end;
            if end < s.len() && s[end] == b'.' {
                end = digits(end + 1);
            }
        } else if s.first() == Some(&b'.') {
            let frac_end = digits(1);
            if frac_end == 1 {
                return 0;
            }
            end = frac_end;
        } else {
            return 0;
        }
        if end < s.len() && (s[end] == b'e' || s[end] == b'E') {
            let mut j = end + 1;
            if j < s.len() && (s[j] == b'+' || s[j] == b'-') {
                j += 1;
            }
            let exp_end = digits(j);
            if exp_end > j {
                end = exp_end;
            }
        }
        end
    }

    fn decimal_value(sign: f64, body: &str) -> f64 {
        // Rust's parser rounds correctly, as JavaScript's does; the grammar was checked by the caller.
        let v: f64 = body.parse().unwrap_or(f64::NAN);
        sign * v
    }

    /// `parseFloat(text)`: the longest leading decimal number after leading whitespace, `Infinity` included,
    /// NaN when there is none.
    pub fn parse_float(text: &str) -> f64 {
        let t = text.trim_start_matches(is_space);
        let (sign, rest) = match t.as_bytes().first() {
            Some(b'-') => (-1.0, &t[1..]),
            Some(b'+') => (1.0, &t[1..]),
            _ => (1.0, t),
        };
        if rest.starts_with("Infinity") {
            return sign * f64::INFINITY;
        }
        let n = decimal_prefix(rest.as_bytes());
        if n == 0 {
            return f64::NAN;
        }
        decimal_value(sign, &rest[..n])
    }

    fn radix_value(digits: &str, radix: u32) -> f64 {
        if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
            return f64::NAN;
        }
        match u128::from_str_radix(digits, radix) {
            Ok(v) => v as f64,
            // Beyond 128 bits: accumulate (may differ from JavaScript in the last place; not reachable by typing a
            // calibration value anyone would use).
            Err(_) => digits.chars().fold(0.0, |acc, c| acc * radix as f64 + c.to_digit(radix).unwrap() as f64),
        }
    }

    /// `Number(text)` for a string: trimmed, empty is 0, `Infinity` with a sign, `0x`/`0o`/`0b` integers, else the
    /// whole text must be one decimal literal or the result is NaN.
    pub fn string_to_number(text: &str) -> f64 {
        let t = trim(text);
        if t.is_empty() {
            return 0.0;
        }
        let b = t.as_bytes();
        if b.len() > 2 && b[0] == b'0' {
            match b[1] {
                b'x' | b'X' => return radix_value(&t[2..], 16),
                b'o' | b'O' => return radix_value(&t[2..], 8),
                b'b' | b'B' => return radix_value(&t[2..], 2),
                _ => {}
            }
        }
        let (sign, rest) = match b[0] {
            b'-' => (-1.0, &t[1..]),
            b'+' => (1.0, &t[1..]),
            _ => (1.0, t),
        };
        if rest == "Infinity" {
            return sign * f64::INFINITY;
        }
        let n = decimal_prefix(rest.as_bytes());
        if n == 0 || n != rest.len() {
            return f64::NAN;
        }
        decimal_value(sign, rest)
    }

    /// `String(x)` for a number (Number::toString with radix 10): shortest round-trip digits, plain notation for
    /// exponents in [-7, 21), otherwise `d.ddde+X`.
    pub fn number_to_string(x: f64) -> String {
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
            return format!("-{}", number_to_string(-x));
        }
        // Rust's `{:e}` prints the shortest digits that round-trip, as ECMAScript requires.
        let sci = format!("{x:e}");
        let (mantissa, exp) = sci.split_once('e').unwrap();
        let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
        let k = digits.len() as i32;
        let n = exp.parse::<i32>().unwrap() + 1;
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
}

/// Direction of (x, y) anticlockwise from +x, in radians, in [0, 2pi).
///
/// Anything not strictly above the x axis is shifted by a full turn, and a result of a full turn or more collapses
/// to 0. The polar axes depend on the consequence for signed zeros: (-0, x < 0) gives pi while (+0, x < 0) gives 0.
pub fn angle_of(y: f64, x: f64) -> f64 {
    let t = js::atan2(y, x);
    let angle = if y > 0.0 { t } else { t + TWO_PI };
    if angle >= TWO_PI { 0.0 } else { angle }
}

pub fn distance_squared(x1: f64, y1: f64, x2: f64, y2: f64) -> f64 {
    let dx = x1 - x2;
    let dy = y1 - y2;
    dx * dx + dy * dy
}

pub fn distance_between(x1: f64, y1: f64, x2: f64, y2: f64) -> f64 {
    distance_squared(x1, y1, x2, y2).sqrt()
}

/// Row-major [a, b, c, d] for the matrix with rows (a, b) and (c, d).
pub type Mat2x2 = [f64; 4];
pub type Vec2 = [f64; 2];

/// 2x2 matrix algebra (`mat` in the TypeScript).
pub mod mat {
    use super::{Mat2x2, Vec2};

    pub fn mat2_det([a, b, c, d]: Mat2x2) -> f64 {
        a * d - b * c
    }

    /// No singularity check: a singular matrix yields IEEE infinities or NaN.
    pub fn mat2_inverse([a, b, c, d]: Mat2x2) -> Mat2x2 {
        let det = a * d - b * c;
        [d / det, -b / det, -c / det, a / det]
    }

    pub fn mat2_product([a, b, c, d]: Mat2x2, [e, f, g, h]: Mat2x2) -> Mat2x2 {
        [a * e + b * g, a * f + b * h, c * e + d * g, c * f + d * h]
    }

    /// Matrix times a column vector.
    pub fn mat2_times_vec([a, b, c, d]: Mat2x2, [x, y]: Vec2) -> Vec2 {
        [a * x + b * y, c * x + d * y]
    }

    /// Row vector times a matrix.
    pub fn vec_times_mat2([x, y]: Vec2, [a, b, c, d]: Mat2x2) -> Vec2 {
        [x * a + y * c, x * b + y * d]
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Circle {
    pub x0: f64,
    pub y0: f64,
    pub radius: f64,
}

/// The circle through three points: radius from the side lengths and Heron's area, center from barycentric
/// weights. No validation; degenerate input gives non-finite numbers, which callers test for.
pub fn circle_through(pts: [Vec2; 3]) -> Circle {
    let [a_, b_, c_] = pts;
    let a = distance_between(b_[0], b_[1], c_[0], c_[1]);
    let b = distance_between(c_[0], c_[1], a_[0], a_[1]);
    let c = distance_between(a_[0], a_[1], b_[0], b_[1]);
    let s = (a + b + c) / 2.0;
    let radius = (a * b * c) / (4.0 * (s * (s - a) * (s - b) * (s - c)).sqrt());
    let (a2, b2, c2) = (a * a, b * b, c * c);
    let wa = a2 * (b2 + c2 - a2);
    let wb = b2 * (a2 + c2 - b2);
    let wc = c2 * (a2 + b2 - c2);
    let wsum = wa + wb + wc;
    Circle {
        x0: (wa * a_[0] + wb * b_[0] + wc * c_[0]) / wsum,
        y0: (wa * a_[1] + wb * b_[1] + wc * c_[1]) / wsum,
        radius,
    }
}

fn is_usable_circle(c: &Circle) -> bool {
    c.x0.is_finite() && c.y0.is_finite() && c.radius.is_finite() && c.radius > 0.0
}

/// Best circle through three or more points. Three points give the exact circumcircle; more use an algebraic
/// least-squares fit for the center and the mean point distance for the radius, which tracks the points better
/// than the algebraic radius does.
pub fn fit_circle(pts: &[Vec2]) -> Option<Circle> {
    let n = pts.len();
    if n < 3 {
        return None;
    }
    if n == 3 {
        let c = circle_through([pts[0], pts[1], pts[2]]);
        return if is_usable_circle(&c) { Some(c) } else { None };
    }
    let (mut sx, mut sy, mut sxx, mut syy, mut sxy, mut sz, mut sxz, mut syz) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for &[x, y] in pts {
        let z = x * x + y * y;
        sx += x;
        sy += y;
        sxx += x * x;
        syy += y * y;
        sxy += x * y;
        sz += z;
        sxz += x * z;
        syz += y * z;
    }
    let nf = n as f64;
    let cxx = sxx - (sx * sx) / nf;
    let cxy = sxy - (sx * sy) / nf;
    let cyy = syy - (sy * sy) / nf;
    let cxz = sxz - (sx * sz) / nf;
    let cyz = syz - (sy * sz) / nf;
    let det = cxx * cyy - cxy * cxy;
    if !det.is_finite() || det.abs() < 1e-12 {
        return None;
    }
    // Cramer's rule on the 2x2 system for the center.
    let rx = cxz / 2.0;
    let ry = cyz / 2.0;
    let x0 = (rx * cyy - cxy * ry) / det;
    let y0 = (cxx * ry - cxy * rx) / det;
    let mut total = 0.0;
    for &[x, y] in pts {
        total += js::hypot(x - x0, y - y0);
    }
    let radius = total / nf;
    if radius.is_finite() && radius > 0.0 { Some(Circle { x0, y0, radius }) } else { None }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ellipse {
    pub x0: f64,
    pub y0: f64,
    pub ax: f64,
    pub ay: f64,
    pub bx: f64,
    pub by: f64,
}

/// Solves the n-by-n system held row-major in `m` (augmented with `r`) by Gaussian elimination with partial
/// pivoting, in place. None when a column has no usable pivot (numerically singular).
fn solve_linear(m: &mut [f64], r: &mut [f64]) -> Option<Vec<f64>> {
    let n = r.len();
    for col in 0..n {
        let mut pivot_row = col;
        for row in col + 1..n {
            if m[row * n + col].abs() > m[pivot_row * n + col].abs() {
                pivot_row = row;
            }
        }
        if !(m[pivot_row * n + col].abs() >= 1e-12) {
            return None;
        }
        if pivot_row != col {
            for k in 0..n {
                m.swap(col * n + k, pivot_row * n + k);
            }
            r.swap(col, pivot_row);
        }
        for row in col + 1..n {
            let f = m[row * n + col] / m[col * n + col];
            if f == 0.0 {
                continue;
            }
            for k in col..n {
                m[row * n + k] -= f * m[col * n + k];
            }
            r[row] -= f * r[col];
        }
    }
    let mut v = vec![0.0; n];
    for row in (0..n).rev() {
        let mut acc = r[row];
        for k in row + 1..n {
            acc -= m[row * n + k] * v[k];
        }
        v[row] = acc / m[row * n + row];
    }
    Some(v)
}

/// Least-squares ellipse through five or more points, as its center plus the semi-major vector (ax, ay) and the
/// semi-minor vector (bx, by), the latter always the former turned a quarter turn anticlockwise and rescaled. The
/// points are centered and scaled to unit size first so the conic fit stays well conditioned at pixel magnitudes.
pub fn fit_ellipse(pts: &[Vec2]) -> Option<Ellipse> {
    let n = pts.len();
    if n < 5 {
        return None;
    }
    let (mut mx, mut my) = (0.0, 0.0);
    for &[x, y] in pts {
        mx += x;
        my += y;
    }
    mx /= n as f64;
    my /= n as f64;
    let mut scale = 0.0f64;
    for &[x, y] in pts {
        scale = scale.max(js::hypot(x - mx, y - my));
    }
    if !(scale > 0.0) {
        return None;
    }

    // Normal equations for A x^2 + B xy + C y^2 + D x + E y = 1.
    let mut nm = [0.0f64; 25];
    let mut rhs = [0.0f64; 5];
    for &[px, py] in pts {
        let x = (px - mx) / scale;
        let y = (py - my) / scale;
        let row = [x * x, x * y, y * y, x, y];
        for i in 0..5 {
            rhs[i] += row[i];
            for j in 0..5 {
                nm[i * 5 + j] += row[i] * row[j];
            }
        }
    }
    let sol = solve_linear(&mut nm, &mut rhs)?;
    let (a, b, c, d, e) = (sol[0], sol[1], sol[2], sol[3], sol[4]);
    let disc = b * b - 4.0 * a * c;
    if !(disc < 0.0) {
        return None;
    }

    let cx = (b * e - 2.0 * c * d) / -disc;
    let cy = (b * d - 2.0 * a * e) / -disc;
    let f = -1.0 + (d * cx + e * cy) / 2.0;
    let theta = js::atan2(b, a - c) / 2.0;
    let q = ((a - c) * (a - c) + b * b).max(0.0).sqrt();
    let r1 = (-f / ((a + c + q) / 2.0)).sqrt();
    let r2 = (-f / ((a + c - q) / 2.0)).sqrt();
    if !(r1.is_finite() && r1 > 0.0 && r2.is_finite() && r2 > 0.0) {
        return None;
    }

    let mut co = js::cos(theta);
    let mut si = js::sin(theta);
    let mut major = r1;
    let mut minor = r2;
    if r2 > r1 {
        (co, si) = (-si, co);
        major = r2;
        minor = r1;
    }
    Some(Ellipse {
        x0: cx * scale + mx,
        y0: cy * scale + my,
        ax: major * scale * co,
        ay: major * scale * si,
        bx: minor * scale * -si,
        by: minor * scale * co,
    })
}

/// Root-mean-square radial error of the points against a circle; 0 for no points.
pub fn circle_fit_residual(pts: &[Vec2], circle: &Circle) -> f64 {
    if pts.is_empty() {
        return 0.0;
    }
    let mut sum = 0.0;
    for &[x, y] in pts {
        let e = js::hypot(x - circle.x0, y - circle.y0) - circle.radius;
        sum += e * e;
    }
    (sum / pts.len() as f64).sqrt()
}

/// Degrees folded into [0, 360) with the remainder operator, so signed zeros survive as they are. A tiny negative
/// input can round up to exactly 360 when shifted; that is folded to 0 to honor the range.
pub fn wrap_degrees(angle_deg: f64) -> f64 {
    let mut r = angle_deg % 360.0;
    if r < 0.0 {
        r += 360.0;
    }
    if r == 360.0 { 0.0 } else { r }
}

/// |sin| of the angle between two vectors, in [0, 1]; 0 when it cannot be measured.
pub fn sine_between(ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    let lengths = js::hypot(ax, ay) * js::hypot(bx, by);
    if !(lengths > 0.0) || !lengths.is_finite() {
        return 0.0;
    }
    let sine = (ax * by - ay * bx).abs() / lengths;
    if sine.is_finite() { sine } else { 0.0 }
}

/// Below this sine (about 0.57 degrees) two directions count as parallel.
pub const MIN_READABLE_SINE: f64 = 0.01;
