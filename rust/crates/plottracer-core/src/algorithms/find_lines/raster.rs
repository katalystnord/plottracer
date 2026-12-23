//! Rust port of `algorithms/findLines/raster.ts`: image operations for Find lines, on row-major planes of
//! width x height.
//!
//! The research pipeline was measured with scipy/skimage; these are the same operations, re-derived from their
//! published definitions so the port measures like the research did:
//! - Gaussian derivatives: scipy's kernel (truncate 4 sigma), mode 'reflect';
//! - grey closing/opening: flat square, separable max/min;
//! - distance transform: exact Euclidean (Felzenszwalb and Huttenlocher);
//! - thinning: Zhang and Suen 1984, the method skimage's skeletonize uses.

use super::geom::js;

#[derive(Clone, Debug, PartialEq)]
pub struct Plane {
    pub data: Vec<f64>,
    pub width: usize,
    pub height: usize,
}

/// scipy 'reflect' boundary: (d c b a | a b c d | d c b a).
fn reflect(i: isize, n: usize) -> usize {
    if n == 1 {
        return 0;
    }
    let period = 2 * n as isize;
    let mut k = i % period;
    if k < 0 {
        k += period;
    }
    if k < n as isize { k as usize } else { (period - 1 - k) as usize }
}

/// The 1-D Gaussian kernel (or its 1st or 2nd derivative, `order`) for x = -r..r.
pub fn gaussian_kernel(sigma: f64, order: u8) -> Vec<f64> {
    let r = (4.0 * sigma + 0.5).floor() as isize;
    let mut k = vec![0.0; (2 * r + 1) as usize];
    let s2 = sigma * sigma;
    let mut sum = 0.0;
    for x in -r..=r {
        let xf = x as f64;
        let v = js::exp((-0.5 * xf * xf) / s2);
        k[(x + r) as usize] = v;
        sum += v;
    }
    for x in -r..=r {
        let xf = x as f64;
        let phi = k[(x + r) as usize] / sum;
        k[(x + r) as usize] = match order {
            0 => phi,
            1 => (-xf / s2) * phi,
            _ => ((xf * xf) / (s2 * s2) - 1.0 / s2) * phi,
        };
    }
    k
}

/// out[i] = sum_x k(x) * in[i - x] along one axis (scipy's gaussian_filter1d); axis 1 runs along rows.
fn convolve_axis(src: &[f64], w: usize, h: usize, k: &[f64], axis: u8) -> Vec<f64> {
    let r = ((k.len() - 1) / 2) as isize;
    let mut out = vec![0.0; src.len()];
    for y in 0..h {
        for x in 0..w {
            let mut s = 0.0;
            for d in -r..=r {
                let v = if axis == 1 { src[y * w + reflect(x as isize - d, w)] } else { src[reflect(y as isize - d, h) * w + x] };
                s += k[(d + r) as usize] * v;
            }
            out[y * w + x] = s;
        }
    }
    out
}

/// scipy.ndimage.gaussian_filter(a, sigma, order=(oy, ox)).
pub fn gaussian(p: &Plane, sigma: f64, oy: u8, ox: u8) -> Vec<f64> {
    let t = convolve_axis(&p.data, p.width, p.height, &gaussian_kernel(sigma, oy), 0);
    convolve_axis(&t, p.width, p.height, &gaussian_kernel(sigma, ox), 1)
}

fn running_extreme(src: &[f64], w: usize, h: usize, size: usize, axis: u8, max: bool) -> Vec<f64> {
    let mut out = vec![0.0; src.len()];
    let lo = (size / 2) as isize;
    let (n, lines) = if axis == 1 { (w, h) } else { (h, w) };
    for l in 0..lines {
        crate::given_up::check();
        for i in 0..n {
            let mut best = if max { f64::NEG_INFINITY } else { f64::INFINITY };
            for d in -lo..size as isize - lo {
                let j = reflect(i as isize + d, n);
                let v = if axis == 1 { src[l * w + j] } else { src[j * w + l] };
                if if max { v > best } else { v < best } {
                    best = v;
                }
            }
            if axis == 1 {
                out[l * w + i] = best;
            } else {
                out[i * w + l] = best;
            }
        }
    }
    out
}

/// Flat square grey dilation (max) or erosion (min), mode 'reflect'.
pub fn grey_filter(p: &Plane, size: usize, max: bool) -> Vec<f64> {
    let t = running_extreme(&p.data, p.width, p.height, size, 1, max);
    running_extreme(&t, p.width, p.height, size, 0, max)
}

/// scipy grey_closing: dilation then erosion.
pub fn grey_closing(p: &Plane, size: usize) -> Vec<f64> {
    let d = grey_filter(p, size, true);
    grey_filter(&Plane { data: d, width: p.width, height: p.height }, size, false)
}

/// scipy grey_opening: erosion then dilation.
pub fn grey_opening(p: &Plane, size: usize) -> Vec<f64> {
    let e = grey_filter(p, size, false);
    grey_filter(&Plane { data: e, width: p.width, height: p.height }, size, true)
}

/// Exact Euclidean distance from each set pixel to the nearest unset one.
pub fn distance_transform(mask: &[u8], w: usize, h: usize) -> Vec<f64> {
    const INF: f64 = 1e20;
    let m = w.max(h);
    let mut f = vec![0.0; m];
    let mut d1 = vec![0.0; m];
    let mut v = vec![0usize; m.max(1)];
    let mut z = vec![0.0; m + 1];
    let mut g: Vec<f64> = mask.iter().take(w * h).map(|&b| if b != 0 { INF } else { 0.0 }).collect();
    let mut pass = |n: usize, idx: &dyn Fn(usize) -> usize, g: &mut [f64]| {
        for i in 0..n {
            f[i] = g[idx(i)];
        }
        let mut k: usize = 0;
        v[0] = 0;
        z[0] = -INF;
        z[1] = INF;
        let parab = |q: usize, vk: usize, f: &[f64]| {
            let (qf, vf) = (q as f64, vk as f64);
            (f[q] + qf * qf - (f[vk] + vf * vf)) / (2.0 * qf - 2.0 * vf)
        };
        for q in 1..n {
            let mut s = parab(q, v[k], &f);
            while s <= z[k] {
                k -= 1;
                s = parab(q, v[k], &f);
            }
            k += 1;
            v[k] = q;
            z[k] = s;
            z[k + 1] = INF;
        }
        k = 0;
        for q in 0..n {
            while z[k + 1] < q as f64 {
                k += 1;
            }
            let dq = q as f64 - v[k] as f64;
            d1[q] = dq * dq + f[v[k]];
        }
        for i in 0..n {
            g[idx(i)] = d1[i];
        }
    };
    for x in 0..w {
        pass(h, &|i| i * w + x, &mut g);
    }
    for y in 0..h {
        pass(w, &|i| y * w + i, &mut g);
    }
    for x in g.iter_mut() {
        *x = x.sqrt();
    }
    g
}

/// scipy binary_dilation with its default 4-connected cross, `iterations` times.
pub fn dilate_cross(mask: &[u8], w: usize, h: usize, iterations: usize) -> Vec<u8> {
    let mut cur = mask.to_vec();
    for _ in 0..iterations {
        let mut nxt = cur.clone();
        for y in 0..h {
            for x in 0..w {
                if cur[y * w + x] != 0 {
                    continue;
                }
                if (x > 0 && cur[y * w + x - 1] != 0) || (x + 1 < w && cur[y * w + x + 1] != 0) || (y > 0 && cur[(y - 1) * w + x] != 0) || (y + 1 < h && cur[(y + 1) * w + x] != 0) {
                    nxt[y * w + x] = 1;
                }
            }
        }
        cur = nxt;
    }
    cur
}

/// Connected-component labels (1..n, 0 the background). `eight` picks the neighborhood; scipy's default is the
/// 4-connected cross. Components are numbered in the order their first pixel is met, row by row.
pub fn label(mask: &[u8], w: usize, h: usize, eight: bool) -> (Vec<i32>, usize) {
    let mut labels = vec![0i32; w * h];
    let mut count = 0usize;
    let mut stack: Vec<usize> = Vec::new();
    for s in 0..w * h {
        if mask[s] == 0 || labels[s] != 0 {
            continue;
        }
        count += 1;
        labels[s] = count as i32;
        stack.push(s);
        while let Some(i) = stack.pop() {
            let (x, y) = ((i % w) as isize, (i / w) as isize);
            for dy in -1..=1isize {
                for dx in -1..=1isize {
                    if (dx == 0 && dy == 0) || (!eight && dx != 0 && dy != 0) {
                        continue;
                    }
                    let (xx, yy) = (x + dx, y + dy);
                    if xx < 0 || yy < 0 || xx >= w as isize || yy >= h as isize {
                        continue;
                    }
                    let j = yy as usize * w + xx as usize;
                    if mask[j] != 0 && labels[j] == 0 {
                        labels[j] = count as i32;
                        stack.push(j);
                    }
                }
            }
        }
    }
    (labels, count)
}

/// Zhang-Suen thinning to a one-pixel centerline.
pub fn skeletonize(mask: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut img: Vec<u8> = mask.iter().take(w * h).map(|&b| u8::from(b != 0)).collect();
    let at = |img: &[u8], x: isize, y: isize| -> u8 {
        if x < 0 || y < 0 || x >= w as isize || y >= h as isize { 0 } else { img[y as usize * w + x as usize] }
    };
    let mut changed = true;
    let mut del: Vec<usize> = Vec::new();
    while changed {
        changed = false;
        crate::given_up::check();
        for step in 0..2 {
            del.clear();
            for y in 0..h as isize {
                for x in 0..w as isize {
                    if img[y as usize * w + x as usize] == 0 {
                        continue;
                    }
                    let p2 = at(&img, x, y - 1);
                    let p3 = at(&img, x + 1, y - 1);
                    let p4 = at(&img, x + 1, y);
                    let p5 = at(&img, x + 1, y + 1);
                    let p6 = at(&img, x, y + 1);
                    let p7 = at(&img, x - 1, y + 1);
                    let p8 = at(&img, x - 1, y);
                    let p9 = at(&img, x - 1, y - 1);
                    let b = p2 + p3 + p4 + p5 + p6 + p7 + p8 + p9;
                    if !(2..=6).contains(&b) {
                        continue;
                    }
                    let seq = [p2, p3, p4, p5, p6, p7, p8, p9, p2];
                    let a = (0..8).filter(|&k| seq[k] == 0 && seq[k + 1] == 1).count();
                    if a != 1 {
                        continue;
                    }
                    if step == 0 {
                        if p2 * p4 * p6 != 0 || p4 * p6 * p8 != 0 {
                            continue;
                        }
                    } else if p2 * p4 * p8 != 0 || p2 * p6 * p8 != 0 {
                        continue;
                    }
                    del.push(y as usize * w + x as usize);
                }
            }
            if !del.is_empty() {
                changed = true;
                for &i in &del {
                    img[i] = 0;
                }
            }
        }
    }
    img
}
