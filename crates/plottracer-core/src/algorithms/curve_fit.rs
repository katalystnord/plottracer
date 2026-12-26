//! Rust port of `algorithms/curveFit.ts`: polynomial fitting by the normal equations (the "naive" approach Engauge
//! uses, a clean-room reimplementation), plus the JavaScript number formatting its text output needs.

pub use super::error_capture::Point2D;
use super::find_lines::geom::js;

pub const CURVE_FIT_MAX_DEGREE: usize = 9;

const OVERFLOW_PIVOT: &str =
    "The system holds values too large to solve - they overflowed to infinity, so no solution can be computed.";
const NOT_SQUARE: &str = "The system does not have one row and one column per unknown, so it cannot be solved.";
const SINGULAR: &str = "Singular matrix - not enough distinct points for this degree.";
const OVERFLOW_SOLUTION: &str = "The system holds values too large to solve - the solution overflowed and is not a number.";

/// Solve A x = b by Gaussian elimination with partial pivoting. Refuses (the TypeScript throws; the message is the
/// same) a near-singular matrix rather than guessing at a reduced-order fit, and separately refuses one that has
/// overflowed: the `< 1e-10` test is false for NaN, so it alone would wave an all-NaN solution through.
pub fn solve_linear_system(a: &[Vec<f64>], b: &[f64]) -> Result<Vec<f64>, String> {
    let n = b.len();
    if a.len() != n || a.iter().any(|row| row.len() != n) {
        return Err(NOT_SQUARE.into());
    }
    let mut m: Vec<Vec<f64>> = a.iter().zip(b).map(|(row, &bi)| row.iter().copied().chain([bi]).collect()).collect();
    for col in 0..n {
        let mut pivot_row = col;
        for r in col + 1..n {
            if m[r][col].abs() > m[pivot_row][col].abs() {
                pivot_row = r;
            }
        }
        if !m[pivot_row][col].is_finite() {
            return Err(OVERFLOW_PIVOT.into());
        }
        if m[pivot_row][col].abs() < 1e-10 {
            return Err(SINGULAR.into());
        }
        m.swap(col, pivot_row);
        for r2 in col + 1..n {
            let factor = m[r2][col] / m[col][col];
            for c in col..=n {
                let v = factor * m[col][c];
                m[r2][c] -= v;
            }
        }
    }
    let mut x = vec![0.0; n];
    for i in (0..n).rev() {
        let mut sum = m[i][n];
        for j in i + 1..n {
            sum -= m[i][j] * x[j];
        }
        x[i] = sum / m[i][i];
    }
    if !x.iter().all(|v| v.is_finite()) {
        return Err(OVERFLOW_SOLUTION.into());
    }
    Ok(x)
}

fn too_large(degree: usize) -> String {
    format!(
        "These x values are too large for a degree {degree} fit: raising them to the power {} overflows to infinity, so no coefficients can be computed. Use a lower degree, or rescale the x values closer to zero.",
        2 * degree
    )
}

/// Coefficients `[a0, a1, ..., a_degree]` of y = a0 + a1 x + ...
///
/// Solved in u = (x - middle) / half the span, which runs from -1 to 1 whatever x is measured in, and written back in
/// x. In x itself, micrometers told in meters made every pivot smaller than the solver's limit and were refused as too
/// few points, and the years 1980 to 2020 lost most of the digits of a cubic.
pub fn fit_polynomial(points: &[Point2D], degree: usize) -> Result<Vec<f64>, String> {
    let (from, to) = (js::min_of(points.iter().map(|p| p.x)), js::max_of(points.iter().map(|p| p.x)));
    let (middle, half) = (from + (to - from) / 2.0, (to - from) / 2.0);
    if !middle.is_finite() || !(half > 0.0) {
        return fit_in_place(points, degree);
    }
    let scaled: Vec<Point2D> = points.iter().map(|p| Point2D { x: (p.x - middle) / half, y: p.y }).collect();
    let in_u = fit_in_place(&scaled, degree)?;
    // Horner's scheme over polynomials: r = r * u + c, with u = (x - middle) / half
    let mut r: Vec<f64> = Vec::new();
    for k in (0..=degree).rev() {
        let mut next = vec![0.0; (r.len() + 1).min(degree + 1)];
        for (i, &c) in r.iter().enumerate() {
            next[i] -= (c * middle) / half;
            next[i + 1] += c / half;
        }
        next[0] += in_u[k];
        r = next;
    }
    // Written back in x, a coefficient can leave what a number holds although the fit itself was solved. Past the top
    // it is infinite; past the bottom it is 0, a flat line drawn as if it were the answer.
    if !r.iter().all(|v| v.is_finite()) || (in_u[degree] != 0.0 && r[degree].abs() < f64::MIN_POSITIVE) {
        return Err(if half > 1.0 {
            too_large(degree)
        } else {
            format!("These x values are too small for a degree {degree} fit: its coefficients overflow to infinity. Use a lower degree, or rescale the x values.")
        });
    }
    Ok(r)
}

/// The fit in x as it is given. A large x at a high degree overflows the normal equations (x to the power 2 * degree)
/// long before anything else complains; that refusal names the two things the user can change, the degree and the x
/// scale, rather than the point count.
fn fit_in_place(points: &[Point2D], degree: usize) -> Result<Vec<f64>, String> {
    let n = degree + 1;
    let mut xtx = vec![vec![0.0f64; n]; n];
    let mut xty = vec![0.0f64; n];
    for p in points {
        let mut powers = vec![0.0f64; 2 * n - 1];
        powers[0] = 1.0;
        for k in 1..powers.len() {
            powers[k] = powers[k - 1] * p.x;
        }
        for r in 0..n {
            xty[r] += powers[r] * p.y;
            for c in 0..n {
                xtx[r][c] += powers[r + c];
            }
        }
    }
    if !xtx.iter().all(|row| row.iter().all(|v| v.is_finite())) || !xty.iter().all(|v| v.is_finite()) {
        return Err(too_large(degree));
    }
    solve_linear_system(&xtx, &xty)
}

pub fn evaluate_polynomial(coefficients: &[f64], x: f64) -> f64 {
    let mut y = 0.0;
    for &c in coefficients.iter().rev() {
        y = y * x + c;
    }
    y
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FitStats {
    /// `None` for a flat series: R² is undefined with no variation to explain.
    pub r_squared: Option<f64>,
    pub rms: f64,
}

/// Whether the values vary at all, for R². Not `ss_tot > 0`: a series flat on the figure comes back through the
/// calibration as 4 and 4.000000000000001, and that noise made R² a nonsense. Variation below a billionth of the
/// values' own size is rounding, not data.
pub fn has_variation(ss_tot: f64, n: usize, mean_y: f64) -> bool {
    let floor = 1e-9 * mean_y.abs().max(1e-300);
    ss_tot > n as f64 * floor * floor
}

pub fn compute_fit_stats(points: &[Point2D], coefficients: &[f64]) -> FitStats {
    let mean_y = points.iter().fold(0.0, |s, p| s + p.y) / points.len() as f64;
    let (mut ss_res, mut ss_tot) = (0.0f64, 0.0f64);
    for p in points {
        let resid = p.y - evaluate_polynomial(coefficients, p.x);
        ss_res += resid * resid;
        ss_tot += (p.y - mean_y) * (p.y - mean_y);
    }
    FitStats {
        // absent when flat: a written-in 1 would claim a perfect fit for a model that explained nothing
        r_squared: if has_variation(ss_tot, points.len(), mean_y) { Some(1.0 - ss_res / ss_tot) } else { None },
        rms: (ss_res / points.len() as f64).sqrt(),
    }
}

/// Data-space points for fitting. For a dataset with slots only each tuple's slot 0 is included, otherwise a
/// datum's caps would be fit as independent curve samples.
///
/// Seam: takes plain data until `model::dataset` and `model::plot_data` are ported. `pixels` are the dataset's
/// pixels in order; `tuples` is `Some` exactly when the dataset has slots (`hasSlots()`), and a pixel's slot is its
/// position in the first tuple that holds it (`getTupleIndex` then `getSlotIndexInTuple`). `pixel_to_data` is the
/// axes'. A one-value axes gives y = NaN where the TypeScript would hold `undefined`.
pub fn get_fit_points(
    pixels: &[(f64, f64)],
    tuples: Option<&[Vec<Option<usize>>]>,
    pixel_to_data: &dyn Fn(f64, f64) -> Vec<f64>,
) -> Vec<Point2D> {
    let mut pts = Vec::new();
    for (i, &(px, py)) in pixels.iter().enumerate() {
        if let Some(tuples) = tuples {
            let slot = tuples
                .iter()
                .find(|t| t.contains(&Some(i)))
                .and_then(|t| t.iter().position(|m| *m == Some(i)));
            if slot != Some(0) {
                continue;
            }
        }
        let d = pixel_to_data(px, py);
        pts.push(Point2D { x: d.first().copied().unwrap_or(f64::NAN), y: d.get(1).copied().unwrap_or(f64::NAN) });
    }
    pts
}

/// "y = a0 + a1·x + a2·x^2 ...", each coefficient to five significant figures.
pub fn format_polynomial(coefficients: &[f64]) -> String {
    let mut s = String::from("y = ");
    for (i, &c) in coefficients.iter().enumerate() {
        if i == 0 {
            s += &js_to_precision(c, 5);
            continue;
        }
        s += if c >= 0.0 { " + " } else { " - " };
        s += &js_to_precision(c.abs(), 5);
        s += "·x";
        if i > 1 {
            s += &format!("^{i}");
        }
    }
    s
}

// --- JavaScript's number formatting, to the character ---

/// The exact decimal digits of |x| rounded to `sig` significant digits, halves away from zero (as `toPrecision` and
/// `toExponential` round: "pick the larger n"), with the decimal exponent of the first digit. Rust prints a double's
/// exact expansion (at most 767 significant digits) when asked for enough precision, so the rounding sees every digit.
fn exact_round(x: f64, sig: usize) -> (Vec<u8>, i32) {
    let s = format!("{:.800e}", x.abs());
    let (mant, exp) = s.split_once('e').unwrap();
    let mut exp: i32 = exp.parse().unwrap();
    let all: Vec<u8> = mant.bytes().filter(|b| b.is_ascii_digit()).map(|b| b - b'0').collect();
    if all.iter().all(|&d| d == 0) {
        return (vec![0; sig], 0);
    }
    let mut digits: Vec<u8> = all[..sig].to_vec();
    if all[sig] >= 5 {
        let mut k = sig;
        loop {
            if k == 0 {
                digits.insert(0, 1);
                digits.pop();
                exp += 1;
                break;
            }
            k -= 1;
            if digits[k] == 9 {
                digits[k] = 0;
            } else {
                digits[k] += 1;
                break;
            }
        }
    }
    (digits, exp)
}

fn digit_str(d: &[u8]) -> String {
    d.iter().map(|&b| (b'0' + b) as char).collect()
}

fn non_finite(x: f64) -> Option<String> {
    if x.is_nan() {
        Some("NaN".into())
    } else if x.is_infinite() {
        Some(if x > 0.0 { "Infinity" } else { "-Infinity" }.into())
    } else {
        None
    }
}

/// `Number.prototype.toPrecision(p)`.
pub fn js_to_precision(x: f64, p: usize) -> String {
    if let Some(s) = non_finite(x) {
        return s;
    }
    let sign = if x < 0.0 { "-" } else { "" };
    let (d, e) = exact_round(x, p);
    let ds = digit_str(&d);
    let body = if e < -6 || e >= p as i32 {
        let mut m = ds[..1].to_string();
        if p > 1 {
            m += ".";
            m += &ds[1..];
        }
        format!("{m}e{}{}", if e >= 0 { "+" } else { "-" }, e.abs())
    } else if e == p as i32 - 1 {
        ds
    } else if e >= 0 {
        format!("{}.{}", &ds[..(e + 1) as usize], &ds[(e + 1) as usize..])
    } else {
        format!("0.{}{}", "0".repeat((-(e + 1)) as usize), ds)
    };
    format!("{sign}{body}")
}

/// `Number.prototype.toExponential(f)`.
pub fn js_to_exponential(x: f64, f: usize) -> String {
    if let Some(s) = non_finite(x) {
        return s;
    }
    let sign = if x < 0.0 { "-" } else { "" };
    let (d, e) = exact_round(x, f + 1);
    let ds = digit_str(&d);
    let m = if f > 0 { format!("{}.{}", &ds[..1], &ds[1..]) } else { ds };
    format!("{sign}{m}e{}{}", if e >= 0 { "+" } else { "-" }, e.abs())
}

/// `Number.prototype.toString()` (and `String(n)`): the shortest digits that round-trip, which Rust's `{:e}` also
/// produces, laid out by JavaScript's rules.
pub fn js_number_to_string(x: f64) -> String {
    if let Some(s) = non_finite(x) {
        return s;
    }
    if x == 0.0 {
        return "0".into();
    }
    let sign = if x < 0.0 { "-" } else { "" };
    let s = format!("{:e}", x.abs());
    let (mant, exp) = s.split_once('e').unwrap();
    let digits: String = mant.chars().filter(|c| c.is_ascii_digit()).collect();
    let k = digits.len() as i32;
    let n = exp.parse::<i32>().unwrap() + 1;
    let body = if k <= n && n <= 21 {
        format!("{digits}{}", "0".repeat((n - k) as usize))
    } else if 0 < n && n <= 21 {
        format!("{}.{}", &digits[..n as usize], &digits[n as usize..])
    } else if -6 < n && n <= 0 {
        format!("0.{}{digits}", "0".repeat((-n) as usize))
    } else {
        let e = n - 1;
        let m = if k == 1 { digits.clone() } else { format!("{}.{}", &digits[..1], &digits[1..]) };
        format!("{m}e{}{}", if e >= 0 { "+" } else { "-" }, e.abs())
    };
    format!("{sign}{body}")
}
