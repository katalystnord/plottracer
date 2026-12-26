//! Rust port of `algorithms/findLines/geom.ts`: small geometry for Find lines. Points are [x, y] in image pixels.
//!
//! Also home to [`js`], the JavaScript number semantics every Find lines module needs to give the TypeScript's
//! answers to the bit: Find lines is a chain of thresholds on pixel measurements, so one ulp of difference in an
//! `atan2` can flip a decision and change a whole line.

pub type Pt = [f64; 2];

/// JavaScript's number semantics where Rust's differ.
///
/// `exp`, `ln`, `log10`, `atan2`, `sin`, `cos`, `tan` and `acos` are fdlibm, the library V8's `Math` uses
/// (`src/base/ieee754.cc`), so they return V8's bits rather than the platform libm's (which differ from V8's in
/// 1 to 17 percent of arguments). Checked bit for bit against Node on 500,000 arguments. The constants and the
/// method are fdlibm's, as kept in FreeBSD's msun and the Rust `libm` crate:
///
/// > Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved.
/// > Developed at SunSoft, a Sun Microsystems, Inc. business.
/// > Permission to use, copy, modify, and distribute this software is freely granted, provided that this notice
/// > is preserved.
pub mod js {
    use std::cmp::Ordering;

    fn hi(x: f64) -> u32 { (x.to_bits() >> 32) as u32 }
    fn lo(x: f64) -> u32 { x.to_bits() as u32 }
    fn scalbn(mut x: f64, mut n: i32) -> f64 {
        let x1p1023 = f64::from_bits(0x7fe0000000000000);
        let x1p53 = f64::from_bits(0x4340000000000000);
        let x1p_1022 = f64::from_bits(0x0010000000000000);
        if n > 1023 { x *= x1p1023; n -= 1023; if n > 1023 { x *= x1p1023; n -= 1023; if n > 1023 { n = 1023; } } }
        else if n < -1022 { x *= x1p_1022 * x1p53; n += 1022 - 53; if n < -1022 { x *= x1p_1022 * x1p53; n += 1022 - 53; if n < -1022 { n = -1022; } } }
        x * f64::from_bits(((0x3ff + n) as u64) << 52)
    }
    pub fn exp(mut x: f64) -> f64 {
        // V8's one departure from fdlibm here: exp(1) is exactly Math.E (fdlibm's answer is one ulp off)
        if x == 1.0 { return std::f64::consts::E; }
        const HALF: [f64; 2] = [0.5, -0.5];
        const LN2HI: f64 = 6.93147180369123816490e-01; const LN2LO: f64 = 1.90821492927058770002e-10; const INVLN2: f64 = 1.44269504088896338700e+00;
        const P1: f64 = 1.66666666666666019037e-01; const P2: f64 = -2.77777777770155933842e-03; const P3: f64 = 6.61375632143793436117e-05; const P4: f64 = -1.65339022054652515390e-06; const P5: f64 = 4.13813679705723846039e-08;
        let mut hx = hi(x); let sign = (hx >> 31) as usize; hx &= 0x7fffffff;
        if hx >= 0x4086232b {
            if x.is_nan() { return x; }
            if x > 709.782712893383973096 { return f64::INFINITY; }
            if x < -745.13321910194110842 { return 0.0; }
        }
        let (hi_, lo_, k): (f64, f64, i32);
        if hx > 0x3fd62e42 {
            k = if hx >= 0x3ff0a2b2 { (INVLN2 * x + HALF[sign]) as i32 } else { 1 - sign as i32 - sign as i32 };
            hi_ = x - k as f64 * LN2HI; lo_ = k as f64 * LN2LO; x = hi_ - lo_;
        } else if hx > 0x3e300000 { k = 0; hi_ = x; lo_ = 0.0; } else { return 1.0 + x; }
        let xx = x * x;
        let c = x - xx * (P1 + xx * (P2 + xx * (P3 + xx * (P4 + xx * P5))));
        let y = 1.0 + (x * c / (2.0 - c) - lo_ + hi_);
        if k == 0 { y } else { scalbn(y, k) }
    }
    const LG1: f64 = 6.666666666666735130e-01; const LG2: f64 = 3.999999999940941908e-01; const LG3: f64 = 2.857142874366239149e-01; const LG4: f64 = 2.222219843214978396e-01; const LG5: f64 = 1.818357216161805012e-01; const LG6: f64 = 1.531383769920937332e-01; const LG7: f64 = 1.479819860511658591e-01;
    /// Reduces x to 2^k (1+f); returns (k, f, hfsq, s, r) or Err(result) for the special cases.
    pub fn ln(x: f64) -> f64 {
        const LN2_HI: f64 = 6.93147180369123816490e-01; const LN2_LO: f64 = 1.90821492927058770002e-10; const TWO54: f64 = 1.80143985094819840000e+16;
        let mut x = x; let mut hx = hi(x) as i32; let lx = lo(x); let mut k: i32 = 0;
        if hx < 0x00100000 {
            if ((hx & 0x7fffffff) as u32 | lx) == 0 { return f64::NEG_INFINITY; }
            if hx < 0 { return f64::NAN; }
            k -= 54; x *= TWO54; hx = hi(x) as i32;
        }
        if hx >= 0x7ff00000 { return x + x; }
        k += (hx >> 20) - 1023; hx &= 0x000fffff;
        let i = (hx + 0x95f64) & 0x100000;
        x = f64::from_bits(((((hx | (i ^ 0x3ff00000)) as u32) as u64) << 32) | lo(x) as u64);
        k += i >> 20;
        let f = x - 1.0;
        if (0x000fffff & (2 + hx)) < 3 {
            if f == 0.0 { if k == 0 { return 0.0; } let dk = k as f64; return dk * LN2_HI + dk * LN2_LO; }
            let r = f * f * (0.5 - 0.33333333333333333 * f);
            if k == 0 { return f - r; } let dk = k as f64; return dk * LN2_HI - ((r - dk * LN2_LO) - f);
        }
        let s = f / (2.0 + f); let dk = k as f64; let z = s * s; let mut i = hx - 0x6147a; let w = z * z; let j = 0x6b851 - hx;
        let t1 = w * (LG2 + w * (LG4 + w * LG6)); let t2 = z * (LG1 + w * (LG3 + w * (LG5 + w * LG7))); i |= j; let r = t2 + t1;
        if i > 0 { let hfsq = 0.5 * f * f; if k == 0 { f - (hfsq - s * (hfsq + r)) } else { dk * LN2_HI - ((hfsq - (s * (hfsq + r) + dk * LN2_LO)) - f) } }
        else if k == 0 { f - s * (f - r) } else { dk * LN2_HI - ((s * (f - r) - dk * LN2_LO) - f) }
    }
    pub fn log10(x: f64) -> f64 {
        const TWO54: f64 = 1.80143985094819840000e+16; const IVLN10: f64 = 4.34294481903251816668e-01; const LOG10_2HI: f64 = 3.01029995663611771306e-01; const LOG10_2LO: f64 = 3.69423907715893078616e-13;
        let mut x = x; let mut hx = hi(x) as i32; let mut lx = lo(x); let mut k: i32 = 0;
        if hx < 0x00100000 {
            if ((hx & 0x7fffffff) as u32 | lx) == 0 { return f64::NEG_INFINITY; }
            if hx < 0 { return f64::NAN; }
            k -= 54; x *= TWO54; hx = hi(x) as i32; lx = lo(x);
        }
        if hx >= 0x7ff00000 { return x + x; }
        if hx == 0x3ff00000 && lx == 0 { return 0.0; }
        k += (hx >> 20) - 1023;
        let i = ((k as u32 & 0x80000000) >> 31) as i32;
        hx = (hx & 0x000fffff) | ((0x3ff - i) << 20);
        let y = (k + i) as f64;
        x = f64::from_bits(((hx as u32 as u64) << 32) | lx as u64);
        let z = y * LOG10_2LO + IVLN10 * ln(x);
        z + y * LOG10_2HI
    }
    pub fn atan(x: f64) -> f64 {
        const ATANHI: [f64; 4] = [4.63647609000806093515e-01, 7.85398163397448278999e-01, 9.82793723247329054082e-01, 1.57079632679489655800e+00];
        const ATANLO: [f64; 4] = [2.26987774529616870924e-17, 3.06161699786838301793e-17, 1.39033110312309984516e-17, 6.12323399573676603587e-17];
        const AT: [f64; 11] = [3.33333333333329318027e-01, -1.99999999998764832476e-01, 1.42857142725034663711e-01, -1.11111104054623557880e-01, 9.09088713343650656196e-02, -7.69187620504482999495e-02, 6.66107313738753120669e-02, -5.83357013379057348645e-02, 4.97687799461593236017e-02, -3.65315727442169155270e-02, 1.62858201153657823623e-02];
        let mut x = x; let mut ix = hi(x); let sign = ix >> 31; ix &= 0x7fffffff;
        if ix >= 0x44100000 { if x.is_nan() { return x; } let z = ATANHI[3] + f64::from_bits(0x0380000000000000); return if sign != 0 { -z } else { z }; }
        let id: i32 = if ix < 0x3fdc0000 { if ix < 0x3e400000 { return x; } -1 } else {
            x = x.abs();
            if ix < 0x3ff30000 { if ix < 0x3fe60000 { x = (2.0 * x - 1.0) / (2.0 + x); 0 } else { x = (x - 1.0) / (x + 1.0); 1 } }
            else if ix < 0x40038000 { x = (x - 1.5) / (1.0 + 1.5 * x); 2 } else { x = -1.0 / x; 3 } };
        let z = x * x; let w = z * z;
        let s1 = z * (AT[0] + w * (AT[2] + w * (AT[4] + w * (AT[6] + w * (AT[8] + w * AT[10])))));
        let s2 = w * (AT[1] + w * (AT[3] + w * (AT[5] + w * (AT[7] + w * AT[9]))));
        if id < 0 { return x - x * (s1 + s2); }
        let z = ATANHI[id as usize] - (x * (s1 + s2) - ATANLO[id as usize] - x);
        if sign != 0 { -z } else { z }
    }
    pub fn atan2(y: f64, x: f64) -> f64 {
        const PI: f64 = 3.1415926535897931160E+00; const PI_LO: f64 = 1.2246467991473531772E-16;
        if x.is_nan() || y.is_nan() { return x + y; }
        let mut ix = hi(x); let lx = lo(x); let mut iy = hi(y); let ly = lo(y);
        if (ix.wrapping_sub(0x3ff00000) | lx) == 0 { return atan(y); }
        let m = ((iy >> 31) & 1) | ((ix >> 30) & 2); ix &= 0x7fffffff; iy &= 0x7fffffff;
        if (iy | ly) == 0 { return match m { 0 | 1 => y, 2 => PI, _ => -PI }; }
        if (ix | lx) == 0 { return if m & 1 != 0 { -PI / 2.0 } else { PI / 2.0 }; }
        if ix == 0x7ff00000 {
            if iy == 0x7ff00000 { return match m { 0 => PI / 4.0, 1 => -PI / 4.0, 2 => 3.0 * PI / 4.0, _ => -3.0 * PI / 4.0 }; }
            return match m { 0 => 0.0, 1 => -0.0, 2 => PI, _ => -PI };
        }
        if ix.wrapping_add(64 << 20) < iy || iy == 0x7ff00000 { return if m & 1 != 0 { -PI / 2.0 } else { PI / 2.0 }; }
        let z = if (m & 2 != 0) && iy.wrapping_add(64 << 20) < ix { 0.0 } else { atan((y / x).abs()) };
        match m { 0 => z, 1 => -z, 2 => PI - (z - PI_LO), _ => (z - PI_LO) - PI }
    }
    fn k_sin(x: f64, y: f64, iy: i32) -> f64 {
        const S1: f64 = -1.66666666666666324348e-01; const S2: f64 = 8.33333333332248946124e-03; const S3: f64 = -1.98412698298579493134e-04; const S4: f64 = 2.75573137070700676789e-06; const S5: f64 = -2.50507602534068634195e-08; const S6: f64 = 1.58969099521155010221e-10;
        let ix = hi(x) & 0x7fffffff;
        if ix < 0x3e400000 && x as i32 == 0 { return x; }
        let z = x * x; let v = z * x; let r = S2 + z * (S3 + z * (S4 + z * (S5 + z * S6)));
        if iy == 0 { x + v * (S1 + z * r) } else { x - ((z * (0.5 * y - v * r) - y) - v * S1) }
    }
    fn k_cos(x: f64, y: f64) -> f64 {
        const C1: f64 = 4.16666666666666019037e-02; const C2: f64 = -1.38888888888741095749e-03; const C3: f64 = 2.48015872894767294178e-05; const C4: f64 = -2.75573143513906633035e-07; const C5: f64 = 2.08757232129817482790e-09; const C6: f64 = -1.13596475577881948265e-11;
        let ix = hi(x) & 0x7fffffff;
        if ix < 0x3e400000 && x as i32 == 0 { return 1.0; }
        let z = x * x; let r = z * (C1 + z * (C2 + z * (C3 + z * (C4 + z * (C5 + z * C6)))));
        if ix < 0x3FD33333 { return 1.0 - (0.5 * z - (z * r - x * y)); }
        let qx = if ix > 0x3fe90000 { 0.28125 } else { f64::from_bits(((ix - 0x00200000) as u64) << 32) };
        let hz = 0.5 * z - qx; let a = 1.0 - qx; a - (hz - (z * r - x * y))
    }
    /// fdlibm's __kernel_tan; `iy` is 1 for tan, -1 for -1/tan.
    fn k_tan(mut x: f64, mut y: f64, iy: i32) -> f64 {
        const T: [f64; 13] = [3.33333333333334091986e-01, 1.33333333333201242699e-01, 5.39682539762260521377e-02, 2.18694882948595424599e-02, 8.86323982359930005737e-03, 3.59207910759131235356e-03, 1.45620945432529025516e-03, 5.88041240820264096874e-04, 2.46463134818469906812e-04, 7.81794442939557092300e-05, 7.14072491382608190305e-05, -1.85586374855275456654e-05, 2.59073051863633712884e-05];
        const PIO4: f64 = 7.85398163397448278999e-01; const PIO4_LO: f64 = 3.06161699786838301793e-17;
        let zero_lo = |v: f64| f64::from_bits(v.to_bits() & 0xFFFF_FFFF_0000_0000);
        let hx = hi(x) as i32; let ix = hx & 0x7fffffff;
        if ix < 0x3e300000 && x as i32 == 0 {
            if ((ix as u32 | lo(x)) | (iy + 1) as u32) == 0 { return 1.0 / x.abs(); }
            if iy == 1 { return x; }
            let w = x + y; let z = zero_lo(w); let v = y - (z - x);
            let a = -1.0 / w; let t = zero_lo(a); let s = 1.0 + t * z;
            return t + a * (s + t * v);
        }
        if ix >= 0x3FE59428 {
            if hx < 0 { x = -x; y = -y; }
            let z = PIO4 - x; let w = PIO4_LO - y; x = z + w; y = 0.0;
        }
        let z = x * x; let w = z * z;
        let r = T[1] + w * (T[3] + w * (T[5] + w * (T[7] + w * (T[9] + w * T[11]))));
        let v = z * (T[2] + w * (T[4] + w * (T[6] + w * (T[8] + w * (T[10] + w * T[12])))));
        let s = z * x;
        let mut r = y + z * (s * (r + v) + y);
        r += T[0] * s;
        let w = x + r;
        if ix >= 0x3FE59428 {
            let v = iy as f64;
            return (1 - ((hx >> 30) & 2)) as f64 * (v - 2.0 * (x - (w * w / (w + v) - r)));
        }
        if iy == 1 { return w; }
        let z = zero_lo(w); let v = r - (z - x);
        let a = -1.0 / w; let t = zero_lo(a); let s = 1.0 + t * z;
        t + a * (s + t * v)
    }
    /// x reduced by multiples of pi/2, fdlibm's __ieee754_rem_pio2: (n, y0, y1). None past 2^19 pi/2.
    fn rem_pio2(x: f64) -> Option<(i32, f64, f64)> {
        const INV_PIO2: f64 = 6.36619772367581382433e-01;
        const PIO2_1: f64 = 1.57079632673412561417e+00; const PIO2_1T: f64 = 6.07710050650619224932e-11; const PIO2_2: f64 = 6.07710050630396597660e-11; const PIO2_2T: f64 = 2.02226624879595063154e-21; const PIO2_3: f64 = 2.02226624871116645580e-21; const PIO2_3T: f64 = 8.47842766036889956997e-32;
        let hx = hi(x) as i32; let ix = hx & 0x7fffffff;
        if ix <= 0x3fe921fb { return Some((0, x, 0.0)); }
        if ix < 0x4002d97c {
            return Some(if hx > 0 {
                let z = x - PIO2_1;
                if ix != 0x3ff921fb { let y0 = z - PIO2_1T; (1, y0, (z - y0) - PIO2_1T) }
                else { let z = z - PIO2_2; let y0 = z - PIO2_2T; (1, y0, (z - y0) - PIO2_2T) }
            } else {
                let z = x + PIO2_1;
                if ix != 0x3ff921fb { let y0 = z + PIO2_1T; (-1, y0, (z - y0) + PIO2_1T) }
                else { let z = z + PIO2_2; let y0 = z + PIO2_2T; (-1, y0, (z - y0) + PIO2_2T) }
            });
        }
        if ix <= 0x413921fb {
            let t = x.abs();
            let n = (t * INV_PIO2 + 0.5) as i32;
            let fn_ = n as f64;
            let mut r = t - fn_ * PIO2_1;
            let mut w = fn_ * PIO2_1T;
            let mut y0;
            let npio2_hw = |n: i32| (((n as f64) * std::f64::consts::FRAC_PI_2).to_bits() >> 32) as i32;
            if n < 32 && ix != npio2_hw(n) {
                y0 = r - w;
            } else {
                let j = ix >> 20;
                y0 = r - w;
                let i = j - ((hi(y0) >> 20) & 0x7ff) as i32;
                if i > 16 {
                    let t = r; w = fn_ * PIO2_2; r = t - w; w = fn_ * PIO2_2T - ((t - r) - w); y0 = r - w;
                    let i = j - ((hi(y0) >> 20) & 0x7ff) as i32;
                    if i > 49 { let t = r; w = fn_ * PIO2_3; r = t - w; w = fn_ * PIO2_3T - ((t - r) - w); y0 = r - w; }
                }
            }
            let y1 = (r - y0) - w;
            return Some(if hx < 0 { (-n, -y0, -y1) } else { (n, y0, y1) });
        }
        None
    }
    pub fn sin(x: f64) -> f64 {
        let ix = hi(x) & 0x7fffffff;
        if ix <= 0x3fe921fb { return k_sin(x, 0.0, 0); }
        if ix >= 0x7ff00000 { return f64::NAN; }
        match rem_pio2(x) { None => x.sin(), Some((n, y0, y1)) => match n & 3 { 0 => k_sin(y0, y1, 1), 1 => k_cos(y0, y1), 2 => -k_sin(y0, y1, 1), _ => -k_cos(y0, y1) } }
    }
    pub fn cos(x: f64) -> f64 {
        let ix = hi(x) & 0x7fffffff;
        if ix <= 0x3fe921fb { return k_cos(x, 0.0); }
        if ix >= 0x7ff00000 { return f64::NAN; }
        match rem_pio2(x) { None => x.cos(), Some((n, y0, y1)) => match n & 3 { 0 => k_cos(y0, y1), 1 => -k_sin(y0, y1, 1), 2 => -k_cos(y0, y1), _ => k_sin(y0, y1, 1) } }
    }
    pub fn tan(x: f64) -> f64 {
        let ix = hi(x) & 0x7fffffff;
        if ix <= 0x3fe921fb { return k_tan(x, 0.0, 1); }
        if ix >= 0x7ff00000 { return f64::NAN; }
        match rem_pio2(x) { None => x.tan(), Some((n, y0, y1)) => k_tan(y0, y1, 1 - ((n & 1) << 1)) }
    }
    pub fn hypot(v: &[f64]) -> f64 {
        let mut max = 0.0f64; let mut nan = false;
        for &x in v { if x.is_nan() { nan = true } else if x.abs() > max { max = x.abs() } }
        if max == f64::INFINITY { return max; } if nan { return f64::NAN; } if max == 0.0 { return 0.0; }
        let (mut sum, mut comp) = (0.0f64, 0.0f64);
        for &x in v { let n = x.abs() / max; let s = n * n - comp; let p = sum + s; comp = (p - sum) - s; sum = p; }
        sum.sqrt() * max
    }

    /// `Math.acos`: fdlibm's __ieee754_acos, as V8 has it. Checked bit for bit against Node on 250,000 arguments
    /// (the platform's acos differs in about 2 percent).
    pub fn acos(x: f64) -> f64 {
        const PIO2_HI: f64 = 1.57079632679489655800e+00; const PIO2_LO: f64 = 6.12323399573676603587e-17;
        const PS0: f64 = 1.66666666666666657415e-01; const PS1: f64 = -3.25565818622400915405e-01; const PS2: f64 = 2.01212532134862925881e-01; const PS3: f64 = -4.00555345006794114027e-02; const PS4: f64 = 7.91534994289814532176e-04; const PS5: f64 = 3.47933107596021167570e-05;
        const QS1: f64 = -2.40339491173441421878e+00; const QS2: f64 = 2.02094576023350569471e+00; const QS3: f64 = -6.88283971605453293030e-01; const QS4: f64 = 7.70381505559019352791e-02;
        let r = |z: f64| {
            let p = z * (PS0 + z * (PS1 + z * (PS2 + z * (PS3 + z * (PS4 + z * PS5)))));
            let q = 1.0 + z * (QS1 + z * (QS2 + z * (QS3 + z * QS4)));
            p / q
        };
        let hx = hi(x); let ix = hx & 0x7fffffff;
        if ix >= 0x3ff00000 {
            if ((ix - 0x3ff00000) | lo(x)) == 0 { return if hx >> 31 != 0 { PIO2_HI + PIO2_HI + PIO2_LO + PIO2_LO } else { 0.0 }; }
            return f64::NAN;
        }
        if ix < 0x3fe00000 {
            if ix <= 0x3c600000 { return PIO2_HI + PIO2_LO; }
            return PIO2_HI - (x - (PIO2_LO - x * r(x * x)));
        }
        if hx >> 31 != 0 {
            let z = (1.0 + x) * 0.5; let s = z.sqrt(); let w = r(z) * s - PIO2_LO;
            return 2.0 * (PIO2_HI - (s + w));
        }
        let z = (1.0 - x) * 0.5; let s = z.sqrt();
        let df = f64::from_bits(s.to_bits() & 0xFFFF_FFFF_0000_0000);
        let c = (z - df * df) / (s + df);
        2.0 * (df + (r(z) * s + c))
    }

    /// `Math.pow` and `**`, as V8's `math::pow` (`src/numbers/ieee754.cc`, `--use-std-math-pow`, on by default):
    /// the C library's pow after JavaScript's special cases, with y = 2 answered as x * x and y = 0.5 as
    /// sqrt(x + 0), the shortcuts its optimizing compilers take. Not fdlibm: V8 keeps fdlibm's pow only behind
    /// that flag. So Node's bits are the platform pow's, and `f64::powf` calls the same one (on wasm it does not).
    /// Checked bit for bit against Node on 400,000 arguments (powers of ten, squares, square roots and general
    /// ones); fdlibm's pow differs on 9 percent of them, a bare `powf` on the squares and square roots.
    pub fn pow(x: f64, y: f64) -> f64 {
        if y.is_nan() { return f64::NAN; }
        if y.is_infinite() && (x == 1.0 || x == -1.0) { return f64::NAN; }
        if y == 2.0 { return x * x; }
        if y == 0.5 { return if x.is_infinite() { f64::INFINITY } else { (x + 0.0).sqrt() }; }
        x.powf(y)
    }

    /// `Math.hypot(a, b)`: V8 scales by the largest and sums with Kahan compensation, which is not `f64::hypot`.
    pub fn hypot2(a: f64, b: f64) -> f64 {
        hypot(&[a, b])
    }

    /// `Math.round`: halves go toward positive infinity.
    pub fn round(x: f64) -> f64 {
        let f = x.floor();
        if x - f >= 0.5 { f + 1.0 } else { f }
    }

    /// `Math.max(a, b)`: NaN if either is.
    pub fn max(a: f64, b: f64) -> f64 {
        if a.is_nan() || b.is_nan() { f64::NAN } else if a > b || (a == b && b == 0.0 && a.is_sign_positive()) { a } else { b }
    }

    /// `Math.min(a, b)`: NaN if either is.
    pub fn min(a: f64, b: f64) -> f64 {
        if a.is_nan() || b.is_nan() { f64::NAN } else if a < b || (a == b && b == 0.0 && a.is_sign_negative()) { a } else { b }
    }

    /// `Math.max(...v)`: -Infinity for none.
    pub fn max_of(v: impl IntoIterator<Item = f64>) -> f64 {
        v.into_iter().fold(f64::NEG_INFINITY, max)
    }

    /// `Math.min(...v)`: Infinity for none.
    pub fn min_of(v: impl IntoIterator<Item = f64>) -> f64 {
        v.into_iter().fold(f64::INFINITY, min)
    }

    /// `Math.sign`.
    pub fn sign(x: f64) -> f64 {
        if x > 0.0 { 1.0 } else if x < 0.0 { -1.0 } else { x }
    }

    /// The ordering a JavaScript comparator's number gives: above 0 after, below 0 before, otherwise (NaN too) equal.
    pub fn ord(c: f64) -> Ordering {
        if c > 0.0 { Ordering::Greater } else if c < 0.0 { Ordering::Less } else { Ordering::Equal }
    }

    /// `Array.prototype.sort` with a numeric comparator: stable, and it never panics on a comparator that is not a
    /// total order (a NaN), where `slice::sort_by` may.
    pub fn sort_by<T: Clone>(v: &mut [T], mut cmp: impl FnMut(&T, &T) -> f64) {
        let n = v.len();
        if n < 2 {
            return;
        }
        let mut idx: Vec<usize> = (0..n).collect();
        let mut buf = idx.clone();
        let mut width = 1;
        while width < n {
            let mut i = 0;
            while i < n {
                let mid = (i + width).min(n);
                let hi = (i + 2 * width).min(n);
                let (mut a, mut b) = (i, mid);
                for slot in buf.iter_mut().take(hi).skip(i) {
                    if a < mid && (b >= hi || cmp(&v[idx[b]], &v[idx[a]]) >= 0.0 || cmp(&v[idx[b]], &v[idx[a]]).is_nan()) {
                        *slot = idx[a];
                        a += 1;
                    } else {
                        *slot = idx[b];
                        b += 1;
                    }
                }
                i = hi;
            }
            std::mem::swap(&mut idx, &mut buf);
            width *= 2;
        }
        let sorted: Vec<T> = idx.iter().map(|&i| v[i].clone()).collect();
        v.clone_from_slice(&sorted);
    }

    /// Numbers ascending, as `sort((a, b) => a - b)`.
    pub fn sort_numbers(v: &mut [f64]) {
        sort_by(v, |a, b| a - b);
    }

    /// The shortest digits that read back as x, and the decimal exponent n with x = 0.d1d2... * 10^n.
    fn shortest(x: f64) -> (String, i32) {
        let s = format!("{:e}", x.abs());
        let (m, e) = s.split_once('e').unwrap();
        let digits: String = m.chars().filter(|c| *c != '.').collect();
        (digits, e.parse::<i32>().unwrap() + 1)
    }

    /// `String(x)`, as a template string writes a number.
    pub fn num_to_string(x: f64) -> String {
        if x.is_nan() {
            return "NaN".into();
        }
        if x == 0.0 {
            return "0".into();
        }
        if x.is_infinite() {
            return if x > 0.0 { "Infinity".into() } else { "-Infinity".into() };
        }
        let sign = if x < 0.0 { "-" } else { "" };
        let (d, n) = shortest(x);
        let k = d.len() as i32;
        let body = if k <= n && n <= 21 {
            format!("{d}{}", "0".repeat((n - k) as usize))
        } else if 0 < n && n <= 21 {
            format!("{}.{}", &d[..n as usize], &d[n as usize..])
        } else if -6 < n && n <= 0 {
            format!("0.{}{d}", "0".repeat((-n) as usize))
        } else {
            let e = n - 1;
            let es = if e >= 0 { format!("+{e}") } else { format!("-{}", -e) };
            if k == 1 { format!("{d}e{es}") } else { format!("{}.{}e{es}", &d[..1], &d[1..]) }
        };
        format!("{sign}{body}")
    }

    /// Rounds a digit string at `keep` digits, halves away from zero (what `toFixed` and `toPrecision` do with the
    /// exact value). Returns the kept digits and whether a carry added a digit in front.
    fn round_digits(digits: &str, keep: usize) -> (String, bool) {
        let b = digits.as_bytes();
        let mut out: Vec<u8> = b[..keep.min(b.len())].to_vec();
        while out.len() < keep {
            out.push(b'0');
        }
        let up = b.len() > keep && b[keep] >= b'5';
        if !up {
            return (String::from_utf8(out).unwrap(), false);
        }
        let mut i = out.len();
        loop {
            if i == 0 {
                out.insert(0, b'1');
                return (String::from_utf8(out).unwrap(), true);
            }
            i -= 1;
            if out[i] == b'9' {
                out[i] = b'0';
            } else {
                out[i] += 1;
                return (String::from_utf8(out).unwrap(), false);
            }
        }
    }

    /// `x.toFixed(f)` for |x| below 1e21 (the only numbers the app formats this way).
    pub fn to_fixed(x: f64, f: usize) -> String {
        if x.is_nan() {
            return "NaN".into();
        }
        if x.abs() >= 1e21 || x.is_infinite() {
            return num_to_string(x);
        }
        let sign = if x < 0.0 { "-" } else { "" };
        // every double's fraction ends within 1074 decimal places, so this is its exact value
        let exact = format!("{:.1074}", x.abs());
        let (int, frac) = exact.split_once('.').unwrap();
        let all = format!("{int}{frac}");
        let (r, carry) = round_digits(&all, int.len() + f);
        let il = int.len() + usize::from(carry);
        let s = if f == 0 { r[..il].to_string() } else { format!("{}.{}", &r[..il], &r[il..]) };
        // "0" for an integer part that is all leading zeros beyond the first
        let s = s.trim_start_matches('0');
        let s = if s.is_empty() || s.starts_with('.') { format!("0{s}") } else { s.to_string() };
        format!("{sign}{s}")
    }

    /// `Number(x.toPrecision(p))`: x rounded to p significant digits, halves away from zero, as a number.
    pub fn round_to_precision(x: f64, p: usize) -> f64 {
        if !x.is_finite() || x == 0.0 {
            return x;
        }
        // 800 significant digits hold any double exactly
        let s = format!("{:.800e}", x.abs());
        let (m, e) = s.split_once('e').unwrap();
        let digits: String = m.chars().filter(|c| *c != '.').collect();
        let mut e: i32 = e.parse().unwrap();
        let (mut r, carry) = round_digits(&digits, p);
        if carry {
            e += 1;
            r.truncate(p);
        }
        let v: f64 = format!("{}.{}e{e}", &r[..1], &r[1..]).parse().unwrap();
        if x < 0.0 { -v } else { v }
    }
}

pub fn sub(a: Pt, b: Pt) -> Pt {
    [a[0] - b[0], a[1] - b[1]]
}
pub fn add(a: Pt, b: Pt) -> Pt {
    [a[0] + b[0], a[1] + b[1]]
}
pub fn mul(a: Pt, s: f64) -> Pt {
    [a[0] * s, a[1] * s]
}
pub fn dot(a: Pt, b: Pt) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
pub fn cross(a: Pt, b: Pt) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
pub fn norm(a: Pt) -> f64 {
    js::hypot2(a[0], a[1])
}
pub fn unit(a: Pt) -> Pt {
    let n = norm(a);
    if n > 0.0 { [a[0] / n, a[1] / n] } else { [0.0, 0.0] }
}

/// Python's round(): halves go to the even neighbor.
pub fn round_half_even(x: f64) -> f64 {
    let f = x.floor();
    let d = x - f;
    if d > 0.5 {
        return f + 1.0;
    }
    if d < 0.5 {
        return f;
    }
    if f % 2.0 == 0.0 { f } else { f + 1.0 }
}

pub fn path_length(p: &[Pt]) -> f64 {
    let mut s = 0.0;
    for i in 1..p.len() {
        s += js::hypot2(p[i][0] - p[i - 1][0], p[i][1] - p[i - 1][1]);
    }
    s
}

/// The leading stretch of `p` within arc length `l`.
pub fn prefix_within(p: &[Pt], l: f64) -> Vec<Pt> {
    if p.len() < 2 {
        return p.to_vec();
    }
    let mut out = vec![p[0]];
    let mut d = 0.0;
    for i in 1..p.len() {
        d += js::hypot2(p[i][0] - p[i - 1][0], p[i][1] - p[i - 1][1]);
        if d > l {
            break;
        }
        out.push(p[i]);
    }
    out
}

/// The mean point; NaN for none, as the TypeScript's 0 / 0.
pub fn centroid(p: &[Pt]) -> Pt {
    let (mut x, mut y) = (0.0, 0.0);
    for q in p {
        x += q[0];
        y += q[1];
    }
    [x / p.len() as f64, y / p.len() as f64]
}

/// Least-squares polynomial, coefficients highest power first (numpy.polyfit), by Householder QR on the scaled
/// Vandermonde matrix. None for no points.
pub fn polyfit(x: &[f64], y: &[f64], deg: usize) -> Option<Vec<f64>> {
    let n = x.len();
    if n == 0 {
        return None;
    }
    let mut sc = 0.0f64;
    for &v in x {
        sc = js::max(sc, v.abs());
    }
    if sc == 0.0 {
        sc = 1.0;
    }
    let m = deg + 1;
    let mut r: Vec<Vec<f64>> = x.iter().map(|&xi| { let t = xi / sc; (0..m).map(|j| t.powf((deg - j) as f64)).collect() }).collect();
    let mut b: Vec<f64> = y.to_vec();
    for k in 0..m.min(n) {
        let mut nrm = 0.0;
        for row in r.iter().skip(k) {
            nrm += row[k] * row[k];
        }
        nrm = nrm.sqrt();
        if nrm < 1e-300 {
            continue;
        }
        let alpha = if r[k][k] > 0.0 { -nrm } else { nrm };
        let mut v = vec![0.0; n];
        v[k] = r[k][k] - alpha;
        for i in k + 1..n {
            v[i] = r[i][k];
        }
        let mut vv = 0.0;
        for vi in v.iter().skip(k) {
            vv += vi * vi;
        }
        if vv < 1e-300 {
            continue;
        }
        for j in k..m {
            let mut s = 0.0;
            for i in k..n {
                s += v[i] * r[i][j];
            }
            s = (2.0 * s) / vv;
            for i in k..n {
                r[i][j] -= s * v[i];
            }
        }
        let mut s = 0.0;
        for i in k..n {
            s += v[i] * b[i];
        }
        s = (2.0 * s) / vv;
        for i in k..n {
            b[i] -= s * v[i];
        }
    }
    let mut c = vec![0.0; m];
    for j in (0..m.min(n)).rev() {
        let mut s = b[j];
        for k in j + 1..m {
            s -= r[j][k] * c[k];
        }
        let d = r[j][j];
        c[j] = if d.abs() < 1e-12 { 0.0 } else { s / d };
    }
    Some(c.iter().enumerate().map(|(j, v)| v / sc.powf((deg - j) as f64)).collect())
}

pub fn polyval(c: &[f64], x: f64) -> f64 {
    let mut s = 0.0;
    for v in c {
        s = s * x + v;
    }
    s
}

/// The fair interpolation between two line ends: a cubic Hermite from p0 leaving along t0 to p1 arriving along
/// t1, interior points only. A dot or a short dash has no direction worth bending to, so `straight` draws a chord.
pub fn hermite(p0: Pt, t0: Pt, p1: Pt, t1: Pt, straight: bool, step: f64) -> Vec<Pt> {
    let l = js::hypot2(p1[0] - p0[0], p1[1] - p0[1]);
    let n = js::max(2.0, (l / step).trunc());
    let mut out = Vec::new();
    let mut i = 1.0;
    while i < n {
        let s = i / n;
        i += 1.0;
        if straight {
            out.push([p0[0] + (p1[0] - p0[0]) * s, p0[1] + (p1[1] - p0[1]) * s]);
            continue;
        }
        let (s2, s3) = (s.powf(2.0), s.powf(3.0));
        let h00 = 2.0 * s3 - 3.0 * s2 + 1.0;
        let h10 = s3 - 2.0 * s2 + s;
        let h01 = -2.0 * s3 + 3.0 * s2;
        let h11 = s3 - s2;
        out.push([
            h00 * p0[0] + h10 * l * t0[0] + h01 * p1[0] + h11 * l * t1[0],
            h00 * p0[1] + h10 * l * t0[1] + h01 * p1[1] + h11 * l * t1[1],
        ]);
    }
    out
}

/// `hermite` with the TypeScript's defaults: curved, a point a pixel.
pub fn hermite_default(p0: Pt, t0: Pt, p1: Pt, t1: Pt) -> Vec<Pt> {
    hermite(p0, t0, p1, t1, false, 1.0)
}

/// Nearest distance from each point of `a` to the point set `b` (small sets).
pub fn nearest_distances(a: &[Pt], b: &[Pt]) -> Vec<f64> {
    crate::given_up::check();
    a.iter()
        .map(|p| {
            let mut best = f64::INFINITY;
            for q in b {
                let d = (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2);
                if d < best {
                    best = d;
                }
            }
            best.sqrt()
        })
        .collect()
}

/// Net turning of a path, sampled every ~3 px so pixel staircases do not add up.
pub fn net_turn(p: &[Pt]) -> f64 {
    if p.len() < 3 {
        return 0.0;
    }
    let mut d = vec![0.0];
    for i in 1..p.len() {
        d.push(d[i - 1] + js::hypot2(p[i][0] - p[i - 1][0], p[i][1] - p[i - 1][1]));
    }
    let total = d[d.len() - 1];
    let mut q: Vec<Pt> = Vec::new();
    let mut j = 0;
    let mut s = 0.0;
    while s < total {
        while j < d.len() && d[j] < s {
            j += 1;
        }
        q.push(p[j.min(p.len() - 1)]);
        s += 3.0;
    }
    if q.len() < 3 {
        return 0.0;
    }
    let mut prev = js::atan2(q[1][1] - q[0][1], q[1][0] - q[0][0]);
    let first = prev;
    let mut acc = prev;
    for i in 2..q.len() {
        let a = js::atan2(q[i][1] - q[i - 1][1], q[i][0] - q[i - 1][0]);
        let mut da = a - prev;
        while da > std::f64::consts::PI {
            da -= 2.0 * std::f64::consts::PI;
        }
        while da < -std::f64::consts::PI {
            da += 2.0 * std::f64::consts::PI;
        }
        acc += da;
        prev = a;
    }
    acc - first
}
