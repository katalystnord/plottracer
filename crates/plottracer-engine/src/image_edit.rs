//! Rust port of `engine/imageEdit.ts`: pure image-editing pixel operations (rotate 90 degrees, flip, crop,
//! fine-angle rotate, mask). Each op returns the new RGBA buffer, its dimensions, and the recorded [`ImageEdit`]
//! whose [`edit_point_map`] carries any point of the OLD image to the NEW one, so calibration handles, data points
//! and measurements stay aligned with the raster.
//!
//! The 90-degree ops and flips are isometries, so distances and areas measured across them stay valid; only the
//! geometry is re-placed.

use plottracer_core::algorithms::find_lines::geom::js;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageEditOp {
    RotateCw,
    RotateCcw,
    FlipH,
    FlipV,
}

impl ImageEditOp {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "rotate-cw" => Self::RotateCw,
            "rotate-ccw" => Self::RotateCcw,
            "flip-h" => Self::FlipH,
            "flip-v" => Self::FlipV,
            _ => return None,
        })
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::RotateCw => "rotate-cw",
            Self::RotateCcw => "rotate-ccw",
            Self::FlipH => "flip-h",
            Self::FlipV => "flip-v",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CropRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// One image edit as the project records it: enough, with nothing else, to carry a point from the image before
/// the edit to the image after.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ImageEdit {
    Crop { from_width: f64, from_height: f64, rect: CropRect },
    Op { op: ImageEditOp, from_width: f64, from_height: f64 },
    Rotate { deg: f64, from_width: f64, from_height: f64 },
    /// `maskRegion`'s identity map (a mask removes evidence, not geometry).
    Identity,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImageEditResult {
    pub data: Vec<u8>,
    pub width: usize,
    pub height: usize,
    /// The edit whose [`edit_point_map`] is this result's `mapPoint` (old-image pixel to new-image pixel).
    pub edit: ImageEdit,
}

impl ImageEditResult {
    pub fn map_point(&self, px: f64, py: f64) -> (f64, f64) {
        edit_point_map(&self.edit, px, py)
    }
}

/// JavaScript's ToUint8Clamp, what a `Uint8ClampedArray` store does: NaN is 0, out of range clamps, and a half
/// rounds to the even neighbor.
pub fn to_uint8_clamp(x: f64) -> u8 {
    if x.is_nan() || x <= 0.0 {
        return 0;
    }
    if x >= 255.0 {
        return 255;
    }
    let f = x.floor();
    let r = if f + 0.5 < x {
        f + 1.0
    } else if x < f + 0.5 {
        f
    } else if f % 2.0 == 0.0 {
        f
    } else {
        f + 1.0
    };
    r as u8
}

/// Clamp a (possibly out-of-bounds, possibly zero-size) crop rectangle to the image; None if nothing usable
/// remains, so a stray click or an off-image drag cannot produce an empty or overflowing crop.
pub fn clamp_crop_rect(rect: &CropRect, w: f64, h: f64) -> Option<CropRect> {
    let cl = |v: f64, hi: f64| js::max(0.0, js::min(hi, js::round(v)));
    let x0 = cl(js::min(rect.x, rect.x + rect.width), w);
    let y0 = cl(js::min(rect.y, rect.y + rect.height), h);
    let x1 = cl(js::max(rect.x, rect.x + rect.width), w);
    let y1 = cl(js::max(rect.y, rect.y + rect.height), h);
    let width = x1 - x0;
    let height = y1 - y0;
    // A NaN width or height fails `< 1` in JavaScript and is kept; the comparison here is written the same way.
    if width < 1.0 || height < 1.0 {
        return None;
    }
    Some(CropRect { x: x0, y: y0, width, height })
}

/// Crop the image to a clamped rectangle. Points shift by the crop origin; a point outside the kept region maps
/// to a negative coordinate (it renders off-canvas), keeping the data and letting the geometry fall where it may.
pub fn crop_image(src: &[u8], w: usize, h: usize, rect: &CropRect) -> Option<ImageEditResult> {
    let c = clamp_crop_rect(rect, w as f64, h as f64)?;
    let (cx, cy, cw, ch) = (c.x as usize, c.y as usize, c.width as usize, c.height as usize);
    let mut dst = vec![0u8; cw * ch * 4];
    for ry in 0..ch {
        for rx in 0..cw {
            let s = ((cy + ry) * w + (cx + rx)) * 4;
            let d = (ry * cw + rx) * 4;
            dst[d..d + 4].copy_from_slice(&src[s..s + 4]);
        }
    }
    Some(ImageEditResult {
        data: dst,
        width: cw,
        height: ch,
        edit: ImageEdit::Crop { from_width: w as f64, from_height: h as f64, rect: c },
    })
}

/// Rotate the image by an arbitrary angle (the fine-angle deskew). `deg` positive is clockwise on screen (image y
/// grows downward). The canvas grows to the rotated bounding box so nothing is clipped; corners outside the
/// original raster are transparent. Sampled bilinearly so a small deskew stays legible. The point map is the exact
/// affine rotation about the image center, so calibrated values are unchanged by a deskew.
pub fn rotate_image_by_angle(src: &[u8], w: usize, h: usize, deg: f64) -> ImageEditResult {
    let phi = (deg * std::f64::consts::PI) / 180.0;
    let cos = js::cos(phi);
    let sin = js::sin(phi);
    let (nw, nh) = rotated_size(w as f64, h as f64, deg);
    let (wf, hf) = (w as f64, h as f64);
    let cx = wf / 2.0;
    let cy = hf / 2.0;
    let ncx = nw as f64 / 2.0;
    let ncy = nh as f64 / 2.0;
    let mut dst = vec![0u8; nw * nh * 4];
    // A tolerance, not an exact bounds test: cos(pi/2) is 6.12e-17, not 0, so at a right angle an edge pixel's
    // inverse-mapped coordinate lands a rounding error outside [0, w-1], and an exact test blanked the outermost
    // row or column. Far below a pixel, so a genuinely outside sample is still refused.
    const EDGE_EPS: f64 = 1e-6;
    for yy in 0..nh {
        for xx in 0..nw {
            let ux = xx as f64 + 0.5 - ncx;
            let uy = yy as f64 + 0.5 - ncy;
            let sx = ux * cos + uy * sin + cx - 0.5;
            let sy = -ux * sin + uy * cos + cy - 0.5;
            let d = (yy * nw + xx) * 4;
            if sx < -EDGE_EPS || sx > wf - 1.0 + EDGE_EPS || sy < -EDGE_EPS || sy > hf - 1.0 + EDGE_EPS {
                continue;
            }
            let sxc = js::min(wf - 1.0, js::max(0.0, sx));
            let syc = js::min(hf - 1.0, js::max(0.0, sy));
            let x0 = sxc.floor();
            let y0 = syc.floor();
            let x1 = js::min(wf - 1.0, x0 + 1.0);
            let y1 = js::min(hf - 1.0, y0 + 1.0);
            // From the clamped coordinates, so an absorbed sample gets a weight of exactly 0.
            let fx = sxc - x0;
            let fy = syc - y0;
            let (x0, y0, x1, y1) = (x0 as usize, y0 as usize, x1 as usize, y1 as usize);
            for c in 0..4 {
                let p00 = src[(y0 * w + x0) * 4 + c] as f64;
                let p10 = src[(y0 * w + x1) * 4 + c] as f64;
                let p01 = src[(y1 * w + x0) * 4 + c] as f64;
                let p11 = src[(y1 * w + x1) * 4 + c] as f64;
                let top = p00 + (p10 - p00) * fx;
                let bot = p01 + (p11 - p01) * fx;
                dst[d + c] = to_uint8_clamp(top + (bot - top) * fy);
            }
        }
    }
    ImageEditResult { data: dst, width: nw, height: nh, edit: ImageEdit::Rotate { deg, from_width: wf, from_height: hf } }
}

/// The canvas a rotation by `deg` grows to (the rotated bounding box). A sub-pixel epsilon comes off before the
/// ceil: at 180 degrees sin is 1.22e-16, and a 5x5 image's box is 5.0000000000000006, which must not ceil to 6
/// (the canvas center would shift half a pixel and the outer ring be lost).
pub fn rotated_size(w: f64, h: f64, deg: f64) -> (usize, usize) {
    let (nw, nh) = rotated_size_f(w, h, deg);
    (nw as usize, nh as usize)
}

fn rotated_size_f(w: f64, h: f64, deg: f64) -> (f64, f64) {
    let phi = (deg * std::f64::consts::PI) / 180.0;
    let cos = js::cos(phi);
    let sin = js::sin(phi);
    const CEIL_EPS: f64 = 1e-9;
    (
        js::max(1.0, ((w * cos).abs() + (h * sin).abs() - CEIL_EPS).ceil()),
        js::max(1.0, ((w * sin).abs() + (h * cos).abs() - CEIL_EPS).ceil()),
    )
}

/// Whether a map of the picture mirrors it: a flip does, a turn, a crop and a scale do not.
pub fn is_mirrored(map: impl Fn(f64, f64) -> (f64, f64)) -> bool {
    let (o, i, j) = (map(0.0, 0.0), map(1.0, 0.0), map(0.0, 1.0));
    (i.0 - o.0) * (j.1 - o.1) - (i.1 - o.1) * (j.0 - o.0) < 0.0
}

/// Old-image point to new-image point for one recorded edit. The only place this arithmetic lives: every op's
/// point map is this function, and so is the placement of anything read from a PDF's drawing
/// (`drawing_placement`), so the record can never describe a different edit from the one that ran.
///
/// Coordinates are continuous: pixel i spans [i, i+1), so the 90-degree ops and flips use `h - y`, not the
/// pixel-index `h - 1 - y` (which left every handle a pixel off its ink).
pub fn edit_point_map(e: &ImageEdit, px: f64, py: f64) -> (f64, f64) {
    match *e {
        ImageEdit::Identity => (px, py),
        ImageEdit::Crop { rect, .. } => (px - rect.x, py - rect.y),
        ImageEdit::Op { op, from_width: w, from_height: h } => match op {
            ImageEditOp::RotateCw => (h - py, px),
            ImageEditOp::RotateCcw => (py, w - px),
            ImageEditOp::FlipH => (w - px, py),
            ImageEditOp::FlipV => (px, h - py),
        },
        ImageEdit::Rotate { deg, from_width: w, from_height: h } => {
            let phi = (deg * std::f64::consts::PI) / 180.0;
            let cos = js::cos(phi);
            let sin = js::sin(phi);
            let (nw, nh) = rotated_size_f(w, h, deg);
            let dx = px - w / 2.0;
            let dy = py - h / 2.0;
            (dx * cos - dy * sin + nw / 2.0, dx * sin + dy * cos + nh / 2.0)
        }
    }
}

/// The rotation (degrees, clockwise-positive) that makes the vector p1 to p2 horizontal and pointing right, for
/// "Auto-straighten" off two calibration points meant to lie on the horizontal axis. 0 for a zero-length pair.
pub fn straighten_angle_from_points(p1: (f64, f64), p2: (f64, f64)) -> f64 {
    let vx = p2.0 - p1.0;
    let vy = p2.1 - p1.1;
    if vx == 0.0 && vy == 0.0 {
        return 0.0;
    }
    (js::atan2(-vy, vx) * 180.0) / std::f64::consts::PI
}

pub fn apply_image_edit_op(op: ImageEditOp, src: &[u8], w: usize, h: usize) -> ImageEditResult {
    let rotate = matches!(op, ImageEditOp::RotateCw | ImageEditOp::RotateCcw);
    let nw = if rotate { h } else { w };
    let nh = if rotate { w } else { h };
    let mut dst = vec![0u8; nw * nh * 4];
    for y in 0..h {
        for x in 0..w {
            let (nx, ny) = match op {
                ImageEditOp::RotateCw => (h - 1 - y, x),
                ImageEditOp::RotateCcw => (y, w - 1 - x),
                ImageEditOp::FlipH => (w - 1 - x, y),
                ImageEditOp::FlipV => (x, h - 1 - y),
            };
            let s = (y * w + x) * 4;
            let d = (ny * nw + nx) * 4;
            dst[d..d + 4].copy_from_slice(&src[s..s + 4]);
        }
    }
    ImageEditResult { data: dst, width: nw, height: nh, edit: ImageEdit::Op { op, from_width: w as f64, from_height: h as f64 } }
}

/// The color of the figure's paper, measured on the ring of pixels immediately OUTSIDE a rectangle.
///
/// Measured, not assumed (tenet 9): journals tint panels and slides have grey backgrounds. Modal rather than
/// mean: a mean of white paper and a black frame line is a grey neither present nor plausible. Ties go to the
/// color seen first in row-major order (the TypeScript's Map insertion order). White when there is nothing to
/// read (the rectangle covers the image, or is degenerate).
pub fn paper_colour_around(src: &[u8], w: usize, h: usize, rect: &CropRect, ring: usize) -> [u8; 3] {
    let mut order: Vec<u32> = Vec::new();
    let mut counts: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();
    if let Some(c) = clamp_crop_rect(rect, w as f64, h as f64) {
        let (cx, cy, cw, ch) = (c.x as usize, c.y as usize, c.width as usize, c.height as usize);
        let x0 = cx.saturating_sub(ring);
        let y0 = cy.saturating_sub(ring);
        let x1 = w.min(cx + cw + ring);
        let y1 = h.min(cy + ch + ring);
        for y in y0..y1 {
            for x in x0..x1 {
                let inside = x >= cx && x < cx + cw && y >= cy && y < cy + ch;
                if inside {
                    continue;
                }
                let s = (y * w + x) * 4;
                let key = ((src[s] as u32) << 16) | ((src[s + 1] as u32) << 8) | src[s + 2] as u32;
                let n = counts.entry(key).or_insert(0);
                if *n == 0 {
                    order.push(key);
                }
                *n += 1;
            }
        }
    }
    let mut best: Option<u32> = None;
    let mut best_count = 0;
    for key in order {
        let n = counts[&key];
        if n > best_count {
            best_count = n;
            best = Some(key);
        }
    }
    match best {
        None => [255, 255, 255],
        Some(b) => [((b >> 16) & 255) as u8, ((b >> 8) & 255) as u8, (b & 255) as u8],
    }
}

fn paint(dst: &mut [u8], w: usize, c: &CropRect, rgb: [u8; 3]) {
    let (cx, cy, cw, ch) = (c.x as usize, c.y as usize, c.width as usize, c.height as usize);
    for y in cy..cy + ch {
        for x in cx..cx + cw {
            let d = (y * w + x) * 4;
            dst[d] = rgb[0];
            dst[d + 1] = rgb[1];
            dst[d + 2] = rgb[2];
            dst[d + 3] = 255;
        }
    }
}

/// The figure as every reader sees it: each masked area blanked in the paper color around it, measured on the
/// picture itself. A mask is a rectangle over the figure, not paint: the picture is never changed, so a mask can
/// be moved or removed. Returns a copy of the picture when nothing is masked.
pub fn with_masks_blanked(src: &[u8], w: usize, h: usize, regions: &[CropRect]) -> Vec<u8> {
    let mut out = src.to_vec();
    for r in regions {
        let Some(c) = clamp_crop_rect(r, w as f64, h as f64) else { continue };
        let rgb = paper_colour_around(src, w, h, &c, 3);
        paint(&mut out, w, &c, rgb);
    }
    out
}

/// Mask an area of the figure: paint it out with the paper color around it. A legend drawn inside the plot box
/// is the series' own ink at the series' own size, so no filter can tell it from data; only the person can, and
/// this is how they say it. An image edit rather than a setting, so every pixel reader honors it at once. The
/// image keeps its size and every point stays where it is.
pub fn mask_region(src: &[u8], w: usize, h: usize, rect: &CropRect) -> Option<ImageEditResult> {
    let c = clamp_crop_rect(rect, w as f64, h as f64)?;
    let rgb = paper_colour_around(src, w, h, &c, 3);
    let mut dst = src.to_vec();
    paint(&mut dst, w, &c, rgb);
    Some(ImageEditResult { data: dst, width: w, height: h, edit: ImageEdit::Identity })
}
