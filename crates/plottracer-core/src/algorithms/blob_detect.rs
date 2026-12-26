//! Rust port of `algorithms/blobDetect.ts`: a binary color mask reduced to one point per scatter marker.
//!
//! [`detect_blobs`] finds the 8-connected groups of selected pixels with their centroid, size and bounding box,
//! filtered by an equivalent-circle diameter window. [`marker_centres`] recovers the marker itself (or markers)
//! inside one blob when thin same-color lines such as error bars touch it and would drag the plain centroid,
//! using a morphological opening with a chamfer disc. Pixel (x, y) is the square [x, x+1) by [y, y+1); positions
//! use that space.

use super::segment_fill::Point2D;

/// A bounding box, `max` one past the last pixel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlobBox {
    pub min_x: f64,
    pub min_y: f64,
    pub max_x: f64,
    pub max_y: f64,
}

/// One connected group of mask pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct Blob {
    pub centroid: Point2D,
    pub area: f64,
    pub diameter: f64,
    pub bbox: BlobBox,
    /// The group's pixel indices (`y * width + x`), ascending; present only when membership was asked for.
    pub members: Option<Vec<i32>>,
}

/// Options of [`detect_blobs`]; `None` means the TypeScript's default.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BlobDetectOptions {
    pub track_membership: bool,
    /// Default 0.
    pub min_diameter: Option<f64>,
    /// Default infinity.
    pub max_diameter: Option<f64>,
}

/// Options of [`marker_centres`]; `None` means the TypeScript's default.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MarkerCentresOptions {
    /// Disc radius of the opening, default 2.
    pub radius: Option<f64>,
    /// The opening keeping at least this share of the blob means a lone marker, default 0.8.
    pub keep: Option<f64>,
    /// Opened parts smaller than this equivalent diameter are dropped, default 0.
    pub min_diameter: Option<f64>,
}

/// Diameter of the circle with the same area as `n` pixels.
fn equivalent_diameter(n: f64) -> f64 {
    2.0 * (n / std::f64::consts::PI).sqrt()
}

/// Calls `visit` with the cell indices of each 8-connected group of nonzero cells in a w-by-h grid, in raster
/// order of each group's first cell. Within a group, cells come in the order of a depth-first stack walk.
pub(crate) fn for_each_component(cells: &[u8], w: usize, h: usize, mut visit: impl FnMut(&[usize])) {
    let mut seen = vec![0u8; w * h];
    let mut stack: Vec<usize> = Vec::new();
    let mut group: Vec<usize> = Vec::new();
    for start in 0..w * h {
        if cells[start] == 0 || seen[start] != 0 {
            continue;
        }
        group.clear();
        seen[start] = 1;
        stack.push(start);
        while let Some(p) = stack.pop() {
            group.push(p);
            let px = p % w;
            let py = p / w;
            for ny in py.saturating_sub(1)..=(py + 1).min(h - 1) {
                for nx in px.saturating_sub(1)..=(px + 1).min(w - 1) {
                    let q = ny * w + nx;
                    if cells[q] != 0 && seen[q] == 0 {
                        seen[q] = 1;
                        stack.push(q);
                    }
                }
            }
        }
        visit(&group);
    }
}

/// The 8-connected groups of nonzero pixels in `mask`, in raster order of each group's first pixel, keeping
/// those whose equivalent diameter lies in the window. A NaN bound rejects everything.
pub fn detect_blobs(mask: &[u8], width: usize, height: usize, opts: BlobDetectOptions) -> Vec<Blob> {
    let min_d = opts.min_diameter.unwrap_or(0.0);
    let max_d = opts.max_diameter.unwrap_or(f64::INFINITY);
    let mut blobs = Vec::new();
    for_each_component(mask, width, height, |group| {
        let n = group.len() as f64;
        let diameter = equivalent_diameter(n);
        if !(diameter >= min_d && diameter <= max_d) {
            return;
        }
        let (mut sum_x, mut sum_y) = (0.0, 0.0);
        let (mut min_x, mut min_y, mut max_x, mut max_y) = (usize::MAX, usize::MAX, 0, 0);
        for &p in group {
            let x = p % width;
            let y = p / width;
            sum_x += x as f64;
            sum_y += y as f64;
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
        }
        let members = opts.track_membership.then(|| {
            let mut m: Vec<i32> = group.iter().map(|&p| p as i32).collect();
            m.sort_unstable();
            m
        });
        blobs.push(Blob {
            centroid: Point2D { x: sum_x / n + 0.5, y: sum_y / n + 0.5 },
            area: n,
            diameter,
            bbox: BlobBox { min_x: min_x as f64, min_y: min_y as f64, max_x: (max_x + 1) as f64, max_y: (max_y + 1) as f64 },
            members,
        });
    });
    blobs
}

/// Chamfer 3-4 distance from every cell to the nearest source cell (straight step 3, diagonal step 4). A forward
/// and a backward raster pass are exact for this metric.
pub(crate) fn chamfer_distance(is_source: &[u8], w: usize, h: usize) -> Vec<f64> {
    let mut d: Vec<f64> = is_source.iter().map(|&s| if s != 0 { 0.0 } else { f64::INFINITY }).collect();
    let (wi, hi) = (w as i64, h as i64);
    let relax = |d: &mut Vec<f64>, i: usize, x: i64, y: i64, dx: i64, dy: i64, cost: f64| {
        let (nx, ny) = (x + dx, y + dy);
        if nx < 0 || nx >= wi || ny < 0 || ny >= hi {
            return;
        }
        let v = d[(ny * wi + nx) as usize] + cost;
        if v < d[i] {
            d[i] = v;
        }
    };
    for y in 0..hi {
        for x in 0..wi {
            let i = (y * wi + x) as usize;
            relax(&mut d, i, x, y, -1, 0, 3.0);
            relax(&mut d, i, x, y, -1, -1, 4.0);
            relax(&mut d, i, x, y, 0, -1, 3.0);
            relax(&mut d, i, x, y, 1, -1, 4.0);
        }
    }
    for y in (0..hi).rev() {
        for x in (0..wi).rev() {
            let i = (y * wi + x) as usize;
            relax(&mut d, i, x, y, 1, 0, 3.0);
            relax(&mut d, i, x, y, 1, 1, 4.0);
            relax(&mut d, i, x, y, 0, 1, 3.0);
            relax(&mut d, i, x, y, -1, 1, 4.0);
        }
    }
    d
}

/// The marker center(s) inside one blob: its centroid, unless an opening with a disc of `radius` removes a real
/// share of it (thin lines attached to the marker), in which case the centroid of each opened part. Falls back
/// to the blob's centroid when it carries no members, when nothing survives the erosion, or when the opening
/// leaves no part of `min_diameter`. `width` is the image width the member indices were taken in.
pub fn marker_centres(blob: &Blob, width: usize, opts: MarkerCentresOptions) -> Vec<Point2D> {
    let radius = opts.radius.unwrap_or(2.0);
    let keep = opts.keep.unwrap_or(0.8);
    let min_diameter = opts.min_diameter.unwrap_or(0.0);
    let fallback = vec![blob.centroid];
    let members = match &blob.members {
        Some(m) if !m.is_empty() => m,
        _ => return fallback,
    };
    if width == 0 {
        return fallback;
    }
    let wi = width as i64;
    let xy = |m: i32| {
        let m = m as i64;
        let x = m % wi;
        (x, (m - x) / wi)
    };

    // A local grid with a one-cell empty border, so the nearest pixel outside the blob is always inside it.
    let (mut lo_x, mut lo_y, mut hi_x, mut hi_y) = (i64::MAX, i64::MAX, i64::MIN, i64::MIN);
    for &m in members {
        let (x, y) = xy(m);
        lo_x = lo_x.min(x);
        hi_x = hi_x.max(x);
        lo_y = lo_y.min(y);
        hi_y = hi_y.max(y);
    }
    // Connected pixels span no more rows or columns than there are of them. Members that do are not one blob, and
    // the grid would be sized by the stray one.
    let n = members.len() as i64;
    if hi_x - lo_x >= n || hi_y - lo_y >= n {
        return fallback;
    }
    let (gx, gy) = (lo_x - 1, lo_y - 1);
    let w = (hi_x - lo_x + 3) as usize;
    let h = (hi_y - lo_y + 3) as usize;
    let mut in_blob = vec![0u8; w * h];
    for &m in members {
        let (x, y) = xy(m);
        in_blob[((y - gy) as usize) * w + (x - gx) as usize] = 1;
    }

    // Erosion: deep pixels are farther than the disc radius from the outside.
    let outside: Vec<u8> = in_blob.iter().map(|&v| if v != 0 { 0 } else { 1 }).collect();
    let to_outside = chamfer_distance(&outside, w, h);
    let reach = 3.0 * radius;
    let mut deep = vec![0u8; w * h];
    let mut deep_count = 0;
    for i in 0..deep.len() {
        if in_blob[i] != 0 && to_outside[i] > reach {
            deep[i] = 1;
            deep_count += 1;
        }
    }
    if deep_count == 0 {
        return fallback;
    }

    // Dilation back, restricted to the blob: the opened set.
    let to_deep = chamfer_distance(&deep, w, h);
    let mut opened = vec![0u8; w * h];
    let mut opened_count = 0usize;
    for i in 0..opened.len() {
        if in_blob[i] != 0 && to_deep[i] <= reach {
            opened[i] = 1;
            opened_count += 1;
        }
    }
    // The opening barely changed the blob: a lone marker, keep its centroid.
    if opened_count as f64 >= keep * members.len() as f64 {
        return fallback;
    }

    // Offsets from the bbox corner keep the sums small; the mean is the same.
    let x0 = blob.bbox.min_x.floor() - 1.0;
    let y0 = blob.bbox.min_y.floor() - 1.0;
    let mut centres = Vec::new();
    for_each_component(&opened, w, h, |part| {
        let n = part.len() as f64;
        if !(equivalent_diameter(n) >= min_diameter) {
            return;
        }
        let (mut sx, mut sy) = (0.0, 0.0);
        for &i in part {
            let lx = (i % w) as f64;
            let ly = (i / w) as f64;
            sx += lx + gx as f64 - x0;
            sy += ly + gy as f64 - y0;
        }
        centres.push(Point2D { x: x0 + sx / n + 0.5, y: y0 + sy / n + 0.5 });
    });
    if centres.is_empty() {
        fallback
    } else {
        centres
    }
}
