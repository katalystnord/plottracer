//! A PDF color as the red, green and blue pdf.js shows it with (`ColorSpace` in pdf.js 4.10, Apache-2.0), so that a
//! color read from the drawing is the one today's app reads.

use hayro::hayro_interpret::hayro_syntax::object::{Array, Dict, Name, Object, Stream};
use hayro::hayro_interpret::hayro_syntax::page::Resources;
use hayro::hayro_interpret::Function;
use std::rc::Rc;

pub enum Space {
    Gray,
    Rgb,
    Cmyk,
    Pattern,
    CalGray { gamma: f64 },
    CalRgb(Box<CalRgb>),
    Lab { white: [f64; 3], range: [f64; 4] },
    Indexed { base: Rc<Space>, table: Vec<u8> },
    /// Separation and DeviceN: another space's color, by a function of the tints.
    Tint { count: usize, base: Rc<Space>, tint: Function },
}

pub struct CalRgb {
    white: [f64; 3],
    black: [f64; 3],
    gamma: [f64; 3],
    matrix: [f64; 9],
}

/// `Uint8ClampedArray`: held to 0 to 255, a half goes to the even number.
fn byte(v: f64) -> u8 {
    if v.is_nan() { 0 } else { v.clamp(0.0, 255.0).round_ties_even() as u8 }
}

const MAX_NESTING: usize = 8;

impl Space {
    /// The space by its name or its definition. None when it is broken: pdf.js then goes on in gray.
    pub fn parse(o: &Object<'_>, res: &Resources<'_>) -> Option<Rc<Space>> {
        Space::nested(o, res, 0)
    }

    fn nested(o: &Object<'_>, res: &Resources<'_>, depth: usize) -> Option<Rc<Space>> {
        if depth > MAX_NESTING {
            return None;
        }
        let array = match o {
            Object::Name(n) => match simple(n) {
                Some(s) => return Some(Rc::new(s)),
                None => match res.get_color_space(n) {
                    Some(o @ Object::Name(_)) => return Space::nested(&o, res, depth + 1),
                    Some(Object::Array(a)) => a,
                    _ => return Some(Rc::new(Space::Gray)),
                },
            },
            Object::Array(a) => a.clone(),
            _ => return Some(Rc::new(Space::Gray)),
        };
        Space::from_array(&array, res, depth).map(Rc::new)
    }

    fn from_array(a: &Array<'_>, res: &Resources<'_>, depth: usize) -> Option<Space> {
        let items: Vec<Object<'_>> = a.iter::<Object<'_>>().collect();
        let Some(Object::Name(mode)) = items.first() else { return None };
        let dict = || items.get(1).cloned().and_then(Object::into_dict);
        let numbers = |d: &Dict<'_>, k: &str| d.get::<Array<'_>>(k).map(|a| a.iter::<f64>().collect::<Vec<f64>>());
        let three = |v: Option<Vec<f64>>| v.and_then(|v| <[f64; 3]>::try_from(v).ok());
        let white = |d: &Dict<'_>| three(numbers(d, "WhitePoint")).filter(|w| w[0] >= 0.0 && w[2] >= 0.0 && w[1] == 1.0);
        let inner = |i: usize| Space::nested(items.get(i)?, res, depth + 1);
        Some(match mode.as_ref() {
            b"CalGray" => {
                let d = dict()?;
                white(&d)?;
                let gamma = d.get::<f64>("Gamma").filter(|g| *g >= 1.0).unwrap_or(1.0);
                Space::CalGray { gamma }
            }
            b"CalRGB" => {
                let d = dict()?;
                let black = three(numbers(&d, "BlackPoint")).filter(|b| b.iter().all(|v| *v >= 0.0)).unwrap_or([0.0; 3]);
                let gamma = three(numbers(&d, "Gamma")).filter(|g| g.iter().all(|v| *v >= 0.0)).unwrap_or([1.0; 3]);
                let matrix = numbers(&d, "Matrix").and_then(|m| <[f64; 9]>::try_from(m).ok()).unwrap_or([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]);
                Space::CalRgb(Box::new(CalRgb { white: white(&d)?, black, gamma, matrix }))
            }
            b"Lab" => {
                let d = dict()?;
                let whole = [-100.0, 100.0, -100.0, 100.0];
                let range = numbers(&d, "Range").and_then(|r| <[f64; 4]>::try_from(r).ok()).filter(|r| r[0] <= r[1] && r[2] <= r[3]).unwrap_or(whole);
                Space::Lab { white: white(&d)?, range }
            }
            b"ICCBased" => {
                let Some(Object::Stream(s)) = items.get(1) else { return None };
                let n = s.dict().get::<i32>("N");
                if let Some(alt) = s.dict().get::<Object<'_>>("Alternate").and_then(|o| Space::nested(&o, res, depth + 1)) {
                    if Some(alt.count() as i32) == n {
                        return Rc::try_unwrap(alt).ok();
                    }
                }
                match n? {
                    1 => Space::Gray,
                    3 => Space::Rgb,
                    4 => Space::Cmyk,
                    _ => return None,
                }
            }
            b"I" | b"Indexed" => {
                let base = inner(1)?;
                let high = if let Some(Object::Number(n)) = items.get(2) { n.as_f64().clamp(0.0, 255.0) as usize } else { return None };
                let mut table = match items.get(3)? {
                    Object::String(s) => s.as_bytes().to_vec(),
                    Object::Stream(s) => Stream::decoded_data(s).ok()?.into_owned(),
                    _ => return None,
                };
                table.resize(base.count() * (high + 1), 0);
                Space::Indexed { base, table }
            }
            b"Separation" | b"DeviceN" => {
                let count = if let Some(Object::Array(names)) = items.get(1) { names.iter::<Name<'_>>().count() } else { 1 };
                Space::Tint { count, base: inner(2)?, tint: Function::new(items.get(3)?)? }
            }
            b"Pattern" => Space::Pattern,
            m => simple(m).unwrap_or(Space::Gray),
        })
    }

    pub fn is_pattern(&self) -> bool {
        matches!(self, Space::Pattern)
    }

    fn count(&self) -> usize {
        match self {
            Space::Gray | Space::CalGray { .. } | Space::Indexed { .. } => 1,
            Space::Rgb | Space::CalRgb(_) | Space::Lab { .. } => 3,
            Space::Cmyk => 4,
            Space::Tint { count, .. } => *count,
            Space::Pattern => 0,
        }
    }

    pub fn rgb(&self, c: &[f64]) -> [u8; 3] {
        let at = |i: usize| c.get(i).copied().unwrap_or(f64::NAN);
        match self {
            Space::Gray => [byte(at(0) * 255.0); 3],
            Space::Rgb => [0, 1, 2].map(|i| byte(at(i) * 255.0)),
            Space::Cmyk => cmyk(at(0), at(1), at(2), at(3)),
            Space::Pattern => [0; 3],
            Space::CalGray { gamma } => [byte((295.8 * at(0).powf(*gamma).powf(0.3333333333333333) - 40.8).max(0.0)); 3],
            Space::CalRgb(s) => s.rgb([at(0), at(1), at(2)]),
            Space::Lab { white, range } => lab(white, range, at(0), at(1), at(2)),
            Space::Indexed { base, table } => {
                let n = base.count();
                let start = at(0) * n as f64;
                let cell = (start.fract() == 0.0 && start >= 0.0).then(|| table.get(start as usize..start as usize + n)).flatten();
                cell.map_or([0; 3], |bytes| base.rgb_of_bytes(bytes))
            }
            Space::Tint { base, .. } => self.tinted(c).map_or([0; 3], |t| base.rgb(&t)),
        }
    }

    fn tinted(&self, c: &[f64]) -> Option<Vec<f64>> {
        let Space::Tint { base, tint, count } = self else { return None };
        let input: Vec<f32> = (0..*count).map(|i| c.get(i).copied().unwrap_or(0.0) as f32).collect();
        let mut out = vec![0f32; tint.num_outputs()];
        tint.eval(&input, &mut out)?;
        out.resize(base.count(), 0.0);
        Some(out.into_iter().map(f64::from).collect())
    }

    /// A color given as bytes, as a table of colors holds them.
    fn rgb_of_bytes(&self, b: &[u8]) -> [u8; 3] {
        let share: Vec<f64> = b.iter().map(|&v| v as f64 / 255.0).collect();
        match self {
            Space::Lab { white, range } => {
                let within = |v: f64, lo: f64, hi: f64| lo + v * (hi - lo);
                lab(white, range, share[0] * 100.0, within(share[1], range[0], range[1]), within(share[2], range[2], range[3]))
            }
            // the tints' color goes through whole bytes on its way
            Space::Tint { base, .. } if !matches!(**base, Space::Lab { .. }) => {
                self.tinted(&share).map_or([0; 3], |t| base.rgb_of_bytes(&t.iter().map(|v| byte(v * 255.0)).collect::<Vec<u8>>()))
            }
            _ => self.rgb(&share),
        }
    }
}

fn simple(name: &[u8]) -> Option<Space> {
    Some(match name {
        b"G" | b"DeviceGray" => Space::Gray,
        b"RGB" | b"DeviceRGB" => Space::Rgb,
        b"CMYK" | b"DeviceCMYK" => Space::Cmyk,
        b"Pattern" => Space::Pattern,
        _ => return None,
    })
}

#[allow(clippy::excessive_precision)]
fn cmyk(c: f64, m: f64, y: f64, k: f64) -> [u8; 3] {
    let r = 255.0
        + c * (-4.387332384609988 * c + 54.48615194189176 * m + 18.82290502165302 * y + 212.25662451639585 * k + -285.2331026137004)
        + m * (1.7149763477362134 * m - 5.6096736904047315 * y + -17.873870861415444 * k - 5.497006427196366)
        + y * (-2.5217340131683033 * y - 21.248923337353073 * k + 17.5119270841813)
        + k * (-21.86122147463605 * k - 189.48180835922747);
    let g = 255.0
        + c * (8.841041422036149 * c + 60.118027045597366 * m + 6.871425592049007 * y + 31.159100130055922 * k + -79.2970844816548)
        + m * (-15.310361306967817 * m + 17.575251261109482 * y + 131.35250912493976 * k - 190.9453302588951)
        + y * (4.444339102852739 * y + 9.8632861493405 * k - 24.86741582555878)
        + k * (-20.737325471181034 * k - 187.80453709719578);
    let b = 255.0
        + c * (0.8842522430003296 * c + 8.078677503112928 * m + 30.89978309703729 * y - 0.23883238689178934 * k + -14.183576799673286)
        + m * (10.49593273432072 * m + 63.02378494754052 * y + 50.606957656360734 * k - 112.23884253719248)
        + y * (0.03296041114873217 * y + 115.60384449646641 * k + -193.58209356861505)
        + k * (-22.33816807309886 * k - 180.12613974708367);
    [byte(r), byte(g), byte(b)]
}

fn lab(white: &[f64; 3], range: &[f64; 4], l: f64, a: f64, b: f64) -> [u8; 3] {
    let g = |x: f64| if x >= 6.0 / 29.0 { x.powi(3) } else { 108.0 / 841.0 * (x - 4.0 / 29.0) };
    let (a, b) = (a.min(range[1]).max(range[0]), b.min(range[3]).max(range[2]));
    let m = (l + 16.0) / 116.0;
    let (x, y, z) = (white[0] * g(m + a / 500.0), white[1] * g(m), white[2] * g(m - b / 200.0));
    let rgb = if white[2] < 1.0 {
        [x * 3.1339 + y * -1.617 + z * -0.4906, x * -0.9785 + y * 1.916 + z * 0.0333, x * 0.072 + y * -0.229 + z * 1.4057]
    } else {
        [x * 3.2406 + y * -1.5372 + z * -0.4986, x * -0.9689 + y * 1.8758 + z * 0.0415, x * 0.0557 + y * -0.204 + z * 1.057]
    };
    rgb.map(|v| byte(v.sqrt() * 255.0))
}

type V3 = [f64; 3];

/// Kept in single precision between the steps, as pdf.js keeps it.
fn single(v: V3) -> V3 {
    v.map(|x| x as f32 as f64)
}

fn times(m: &[f64; 9], v: V3) -> V3 {
    let f = |i: usize| m[i] as f32 as f64;
    single([f(0) * v[0] + f(1) * v[1] + f(2) * v[2], f(3) * v[0] + f(4) * v[1] + f(5) * v[2], f(6) * v[0] + f(7) * v[1] + f(8) * v[2]])
}

const BRADFORD: [f64; 9] = [0.8951, 0.2664, -0.1614, -0.7502, 1.7135, 0.0367, 0.0389, -0.0685, 1.0296];
const BRADFORD_INVERSE: [f64; 9] = [0.9869929, -0.1470543, 0.1599627, 0.4323053, 0.5183603, 0.0492912, -0.0085287, 0.0400428, 0.9684867];
const XYZ_TO_RGB: [f64; 9] = [3.2404542, -1.5371385, -0.4985314, -0.9692660, 1.8760108, 0.0415560, 0.0556434, -0.2040259, 1.0572252];

impl CalRgb {
    fn rgb(&self, c: V3) -> [u8; 3] {
        let lin: [f64; 3] = std::array::from_fn(|i| {
            let v = c[i].clamp(0.0, 1.0);
            if v == 1.0 { 1.0 } else { v.powf(self.gamma[i]) }
        });
        let m = &self.matrix;
        let xyz = single([
            m[0] * lin[0] + m[3] * lin[1] + m[6] * lin[2],
            m[1] * lin[0] + m[4] * lin[1] + m[7] * lin[2],
            m[2] * lin[0] + m[5] * lin[1] + m[8] * lin[2],
        ]);
        let adapted = |v: V3, to: V3| {
            let lms = times(&BRADFORD, v);
            times(&BRADFORD_INVERSE, single(std::array::from_fn(|i| lms[i] * to[i])))
        };
        let w = self.white;
        let flat = if w[0] == 1.0 && w[2] == 1.0 { xyz } else { adapted(xyz, w.map(|v| 1.0 / v)) };
        let black = if self.black == [0.0; 3] {
            flat
        } else {
            single(std::array::from_fn(|i| {
                let scale = 1.0 / (1.0 - decode_l(self.black[i]));
                flat[i] * scale + (1.0 - scale)
            }))
        };
        let srgb = times(&XYZ_TO_RGB, adapted(black, [0.95047, 1.0, 1.08883]));
        srgb.map(|v| {
            let out = if v <= 0.0031308 {
                (12.92 * v).clamp(0.0, 1.0)
            } else if v >= 0.99554525 {
                1.0
            } else {
                (1.055 * v.powf(1.0 / 2.4) - 0.055).clamp(0.0, 1.0)
            };
            byte(out * 255.0)
        })
    }
}

fn decode_l(l: f64) -> f64 {
    if l < 0.0 {
        -decode_l(-l)
    } else if l > 8.0 {
        ((l + 16.0) / 116.0).powi(3)
    } else {
        l * (24.0f64 / 116.0).powi(3) / 8.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_half_goes_to_the_even_number() {
        assert_eq!([0.5, 1.5, 2.5, -3.0, 300.0, f64::NAN].map(byte), [0, 2, 2, 0, 255, 0]);
    }

    /// Read off pdf.js 4.10 (`ColorSpace.singletons.cmyk.getRgb`, and a `LabCS` and a `CalRGBCS` made by hand):
    /// see `tests/golden_pdf.rs` for whole files.
    #[test]
    fn process_colors_are_pdf_js_s() {
        assert_eq!(cmyk(0.0, 0.0, 0.0, 0.0), [255, 255, 255]);
        assert_eq!(cmyk(0.0, 0.0, 0.0, 1.0), [44, 46, 53]);
    }
}
