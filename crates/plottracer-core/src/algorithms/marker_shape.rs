//! Rust port of `algorithms/markerShape.ts`: a marker's shape measured off its pixels, and how unlike two markers are.
//!
//! Compared directly (a legend sample's marker against the plot's markers), with no vocabulary of named shapes in
//! between. Measured: the outline (how far the marker reaches along 16 directions, over its mean reach), how filled
//! it is (ink over the area the outline encloses), how much of its reach it fills (ink over the disc of its mean
//! reach; a cross or plus is thin), and its size (mean reach).

#[derive(Clone, Debug, PartialEq)]
pub struct MarkerShape {
    /// Mean reach from the center, px.
    pub size: f64,
    /// Reach per direction (16, from +x turning toward +y), over the mean reach.
    pub reach: Vec<f64>,
    /// Ink over the area the outline encloses.
    pub fill: f64,
    /// Ink over the disc of the mean reach.
    pub mass: f64,
    /// Ink pixels.
    pub area: usize,
}

/// How many directions a marker's reach is measured in.
pub const DIRS: usize = 16;

/// Closer than this, two markers are one marker, whatever their sizes (measured: the same marker within 0.88;
/// different kinds at least 1.23 generated, 1.47 on real figures).
pub const SAME_MARKER: f64 = 1.0;

/// The positions ink takes along one direction, for a grid with every empty stretch narrowed to one cell and one empty
/// cell at either end. An empty row or column is open to the border along its whole length, so what the ink encloses
/// is unchanged, and the grid's size follows the ink rather than how far a stray pixel lies from it.
struct Packed {
    values: Vec<i64>,
    cells: Vec<usize>,
}

impl Packed {
    fn of(mut values: Vec<i64>) -> Packed {
        values.sort_unstable();
        values.dedup();
        let mut cells: Vec<usize> = Vec::with_capacity(values.len());
        for (k, &v) in values.iter().enumerate() {
            cells.push(match k {
                0 => 1,
                _ => cells[k - 1] + if v - 1 == values[k - 1] { 1 } else { 2 },
            });
        }
        Packed { values, cells }
    }
    fn cell(&self, v: i64) -> usize {
        self.cells[self.values.partition_point(|&u| u < v)]
    }
    fn size(&self) -> usize {
        self.cells.last().map_or(0, |c| c + 2)
    }
}

/// The shape of the marker whose pixels (indices into a `w`-wide image) are `pix`; `None` for fewer than 4.
pub fn marker_shape(pix: &[i64], w: i64) -> Option<MarkerShape> {
    if pix.len() < 4 || w <= 0 {
        return None;
    }
    let xy = |i: i64| -> (i64, i64) {
        let x = i % w;
        (x, (i - x) / w)
    };
    let (mut sx, mut sy) = (0.0f64, 0.0f64);
    for &i in pix {
        let (x, y) = xy(i);
        sx += x as f64;
        sy += y as f64;
    }
    let (cx, cy) = (sx / pix.len() as f64, sy / pix.len() as f64);
    // the support function: the furthest any pixel reaches along each direction, each pixel a unit square (so its far
    // corner); defined in every direction even for a marker 5 px across
    let mut reach = vec![f64::NEG_INFINITY; DIRS];
    for (k, r) in reach.iter_mut().enumerate() {
        let a = (k as f64 * 2.0 * std::f64::consts::PI) / DIRS as f64;
        let (ux, uy) = (a.cos(), a.sin());
        let corner = 0.5 * (ux.abs() + uy.abs());
        for &i in pix {
            let (x, y) = xy(i);
            let d = (x as f64 - cx) * ux + (y as f64 - cy) * uy + corner;
            if d > *r {
                *r = d;
            }
        }
    }
    let mut mean = reach.iter().fold(0.0, |a, b| a + b) / DIRS as f64;
    if mean == 0.0 || mean.is_nan() {
        mean = 1.0;
    }
    // the area the outline encloses: the bounding box less what can be reached from its border without crossing ink
    let columns = Packed::of(pix.iter().map(|&i| xy(i).0).collect());
    let rows = Packed::of(pix.iter().map(|&i| xy(i).1).collect());
    let (bw, bh) = (columns.size(), rows.size());
    let mut ink = vec![false; bw * bh];
    for &i in pix {
        let (x, y) = xy(i);
        ink[rows.cell(y) * bw + columns.cell(x)] = true;
    }
    let mut out = vec![false; bw * bh];
    let mut stack = vec![0usize];
    out[0] = true;
    while let Some(j) = stack.pop() {
        let (x, y) = ((j % bw) as i64, (j / bw) as i64);
        for (nx, ny) in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)] {
            if nx < 0 || ny < 0 || nx >= bw as i64 || ny >= bh as i64 {
                continue;
            }
            let n = ny as usize * bw + nx as usize;
            if out[n] || ink[n] {
                continue;
            }
            out[n] = true;
            stack.push(n);
        }
    }
    let enclosed = out.iter().filter(|o| !**o).count();
    let n = pix.len() as f64;
    Some(MarkerShape {
        size: mean,
        reach: reach.iter().map(|r| r / mean).collect(),
        fill: n / enclosed.max(1) as f64,
        mass: n / (std::f64::consts::PI * mean * mean),
        area: pix.len(),
    })
}

/// How unlike two markers are, 0 the same: the outline, the fill and the mass, not the size (a legend may draw its
/// markers at half the plot's size).
pub fn marker_distance(a: &MarkerShape, b: &MarkerShape) -> f64 {
    let mut r = 0.0;
    for k in 0..DIRS {
        r += (a.reach[k] - b.reach[k]).abs();
    }
    r / DIRS as f64 / 0.05 + (a.fill - b.fill).abs() / 0.15 + (a.mass - b.mass).abs() / 0.15
}
