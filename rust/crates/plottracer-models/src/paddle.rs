//! Rust port of `ui/electron-ocr-paddle.cjs`: the PP-OCRv6 tiny pipeline, pixels in, lines and words out.
//!
//! Every number (the 64 px detection floor, the 0.3 / 0.6 / 1.5 box thresholds, the 48 px recognition height, the
//! mid-gray padding) is PaddleX 3.x's own default; the accuracy was measured with them, so changing one is a new
//! measurement. The reasons for the departures (axis-aligned boxes, no quarter turn for tall boxes, white paper round
//! the region, one row read as one line) and what each measured are in that file.

use crate::picture::Picture;
use crate::runtime::{Model, Stop};
use plottracer_core::algorithms::find_lines::geom::js;
use plottracer_engine::ocr_words_to_ticks::{OcrWord, WordBox};

const DET_LIMIT_SIDE: f64 = 64.0;
const DET_MAX_SIDE: f64 = 4000.0;
const DET_THRESH: f64 = 0.3;
const DET_BOX_THRESH: f64 = 0.6;
const DET_UNCLIP: f64 = 1.5;
const DET_MIN_SIZE: f64 = 3.0;
const DET_MEAN: [f64; 3] = [0.485, 0.456, 0.406];
const DET_STD: [f64; 3] = [0.229, 0.224, 0.225];
const REC_HEIGHT: usize = 48;
const REC_MIN_WIDTH: f64 = 320.0;
const REC_MAX_WIDTH: usize = 3200;
/// A gap wider than this, in line heights, ends a word even when the recognizer wrote no space.
const WORD_GAP_HEIGHTS: f64 = 1.15;
/// White border added round a region before detection, as a fraction of its short side.
const PAD_FRACTION: f64 = 0.5;
/// Margin round a single detected row, in row heights, before it is read as one line.
const ROW_MARGIN: f64 = 0.25;

/// Three bytes a pixel, in the order the models take them (blue first).
pub struct Bgr {
    pub data: Vec<u8>,
    pub width: usize,
    pub height: usize,
}

struct Tap {
    s: usize,
    s1: usize,
    a0: i32,
    a1: i32,
}

/// OpenCV's source index and 11-bit weights for one output coordinate of a linear resize.
fn linear_tap(d: usize, scale: f64, size: usize) -> Tap {
    let mut f = (d as f64 + 0.5) * scale - 0.5;
    let mut s = f.floor();
    f -= s;
    if s < 0.0 {
        f = 0.0;
        s = 0.0;
    }
    if s + 1.0 >= size as f64 {
        f = 0.0;
        s = size as f64 - 1.0;
    }
    let s = s as usize;
    Tap { s, s1: (s + 1).min(size - 1), a0: js::round((1.0 - f) * 2048.0) as i32, a1: js::round(f * 2048.0) as i32 }
}

/// Bilinear resize reproducing OpenCV's `cv2.resize(INTER_LINEAR)` on 8-bit images to the unit: a float resize that
/// differed by fractions of a gray level split a real axis row in two.
pub fn resize(src: &Bgr, to_w: usize, to_h: usize) -> Bgr {
    let (w, h) = (src.width, src.height);
    let xt: Vec<Tap> = (0..to_w).map(|x| linear_tap(x, w as f64 / to_w as f64, w)).collect();
    let fill = |y: usize, r: &mut Vec<i32>| {
        r.clear();
        let line = &src.data[y * w * 3..(y + 1) * w * 3];
        for t in &xt {
            for c in 0..3 {
                r.push(line[t.s * 3 + c] as i32 * t.a0 + line[t.s1 * 3 + c] as i32 * t.a1);
            }
        }
    };
    let mut out = Vec::with_capacity(to_w * to_h * 3);
    // the two source rows in hand: an output row above or below usually needs one of them again
    let (mut at0, mut at1) = (usize::MAX, usize::MAX);
    let (mut r0, mut r1) = (Vec::new(), Vec::new());
    for y in 0..to_h {
        let t = linear_tap(y, h as f64 / to_h as f64, h);
        if at0 != t.s {
            if at1 == t.s {
                std::mem::swap(&mut r0, &mut r1);
                std::mem::swap(&mut at0, &mut at1);
            } else {
                fill(t.s, &mut r0);
                at0 = t.s;
            }
        }
        if at1 != t.s1 {
            fill(t.s1, &mut r1);
            at1 = t.s1;
        }
        for (a, b) in r0.iter().zip(&r1) {
            let v = (((t.a0 * (a >> 4)) >> 16) + ((t.a1 * (b >> 4)) >> 16) + 2) >> 2;
            out.push(v.clamp(0, 255) as u8);
        }
    }
    Bgr { data: out, width: to_w, height: to_h }
}

/// RGBA to BGR, transparency laid over white paper.
pub fn to_bgr(img: &Picture) -> Bgr {
    let px = img.as_canvas();
    let mut data = Vec::with_capacity(img.width * img.height * 3);
    for p in px.chunks_exact(4) {
        if p[3] == 255 {
            data.extend_from_slice(&[p[2], p[1], p[0]]);
        } else {
            let a = p[3] as f64 / 255.0;
            data.extend([2, 1, 0].map(|c| js::round(p[c] as f64 * a + 255.0 * (1.0 - a)) as u8));
        }
    }
    Bgr { data, width: img.width, height: img.height }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PixelBox {
    pub x0: usize,
    pub y0: usize,
    pub x1: usize,
    pub y1: usize,
}

fn crop(img: &Bgr, b: &PixelBox) -> Bgr {
    let mut data = Vec::with_capacity((b.x1 - b.x0) * (b.y1 - b.y0) * 3);
    for y in b.y0..b.y1 {
        data.extend_from_slice(&img.data[(y * img.width + b.x0) * 3..(y * img.width + b.x1) * 3]);
    }
    Bgr { data, width: b.x1 - b.x0, height: b.y1 - b.y0 }
}

/// The size the detector is given for a `w` x `h` image.
fn det_size(w: usize, h: usize) -> (usize, usize) {
    let (wf, hf) = (w as f64, h as f64);
    let mut ratio = if wf.min(hf) < DET_LIMIT_SIDE { DET_LIMIT_SIDE / wf.min(hf) } else { 1.0 };
    let mut rh = (hf * ratio).trunc();
    let mut rw = (wf * ratio).trunc();
    if rh.max(rw) > DET_MAX_SIDE {
        ratio = DET_MAX_SIDE / rh.max(rw);
        rh = (rh * ratio).trunc();
        rw = (rw * ratio).trunc();
    }
    let on_grid = |v: f64| (js::round(v / 32.0) * 32.0).max(32.0) as usize;
    (on_grid(rw), on_grid(rh))
}

/// Text boxes in image pixels, from the detector's probability map; axis-aligned, in reading order.
pub fn detect(det: &mut Model, img: &Bgr, stop: &Stop) -> Result<Vec<PixelBox>, String> {
    let (w, h) = (img.width, img.height);
    let (rw, rh) = det_size(w, h);
    let resized;
    let src = if (rw, rh) == (w, h) {
        img
    } else {
        resized = resize(img, rw, rh);
        &resized
    };
    let plane = rw * rh;
    let mut t = vec![0f32; 3 * plane];
    for c in 0..3 {
        let table: Vec<f32> = (0..256).map(|v| ((v as f64 / 255.0 - DET_MEAN[c]) / DET_STD[c]) as f32).collect();
        for (o, p) in t[c * plane..(c + 1) * plane].iter_mut().zip(src.data.chunks_exact(3)) {
            *o = table[p[c] as usize];
        }
    }
    let out = det.run([1, 3, rh, rw], t, stop)?;
    let pred = out.first().map(|o| &o.data).filter(|d| d.len() >= plane).ok_or("the text finder answered in a shape it should not")?;
    Ok(boxes_from_map(pred, rw, rh, w, h))
}

fn boxes_from_map(pred: &[f32], rw: usize, rh: usize, w: usize, h: usize) -> Vec<PixelBox> {
    let plane = rw * rh;
    let on = |p: usize| pred[p] as f64 > DET_THRESH;
    let mut seen = vec![false; plane];
    let mut boxes: Vec<PixelBox> = Vec::new();
    let mut stack = Vec::new();
    for start in 0..plane {
        if seen[start] || !on(start) {
            continue;
        }
        let (mut min_x, mut min_y, mut max_x, mut max_y) = (rw, rh, 0usize, 0usize);
        seen[start] = true;
        stack.push(start);
        while let Some(p) = stack.pop() {
            let (px, py) = (p % rw, p / rw);
            min_x = min_x.min(px);
            max_x = max_x.max(px);
            min_y = min_y.min(py);
            max_y = max_y.max(py);
            for ny in py.saturating_sub(1)..=(py + 1).min(rh - 1) {
                for nx in px.saturating_sub(1)..=(px + 1).min(rw - 1) {
                    let q = ny * rw + nx;
                    if !seen[q] && on(q) {
                        seen[q] = true;
                        stack.push(q);
                    }
                }
            }
        }
        let (bw, bh) = ((max_x - min_x) as f64, (max_y - min_y) as f64);
        if bw.min(bh) < DET_MIN_SIZE {
            continue;
        }
        let mut sum = 0.0;
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                sum += pred[y * rw + x] as f64;
            }
        }
        if sum / ((bw + 1.0) * (bh + 1.0)) < DET_BOX_THRESH {
            continue;
        }
        // the unclip: grow the shrunk text kernel back out by area x ratio / perimeter
        let d = (bw * bh * DET_UNCLIP) / (2.0 * (bw + bh));
        if bw.min(bh) + 2.0 * d < DET_MIN_SIZE + 2.0 {
            continue;
        }
        let (sx, sy) = (w as f64 / rw as f64, h as f64 / rh as f64);
        let hold = |v: f64, s: f64, hi: usize| js::round(v * s).min(hi as f64).max(0.0) as usize;
        let b = PixelBox {
            x0: hold(min_x as f64 - d, sx, w),
            y0: hold(min_y as f64 - d, sy, h),
            x1: hold(max_x as f64 + d, sx, w),
            y1: hold(max_y as f64 + d, sy, h),
        };
        if b.x1 > b.x0 && b.y1 > b.y0 {
            boxes.push(b);
        }
    }
    // PaddleX's reading order: top to bottom, and left to right within 10 px of the same row
    boxes.sort_by_key(|b| (b.y0, b.x0));
    for i in 0..boxes.len().saturating_sub(1) {
        for j in (0..=i).rev() {
            let (a, b) = (boxes[j], boxes[j + 1]);
            if b.y0.abs_diff(a.y0) < 10 && b.x0 < a.x0 {
                boxes.swap(j, j + 1);
            } else {
                break;
            }
        }
    }
    boxes
}

struct Picked {
    ch: String,
    p: f64,
    t: usize,
}

struct Line {
    picked: Vec<Picked>,
    /// Columns of the line image per time step, and the line image's width.
    px_per_step: f64,
    width: f64,
    step_heights: f64,
}

impl Line {
    fn to_x(&self, step: usize) -> f64 {
        (step as f64 * self.px_per_step).min(self.width).max(0.0)
    }
}

/// Read one line image: its characters with their time steps, so words can be given their own boxes afterwards.
fn recognize(rec: &mut Model, chars: &[String], img: &Bgr, stop: &Stop) -> Result<Line, String> {
    let (w, h) = (img.width as f64, img.height as f64);
    let ratio = w / h;
    let high = REC_HEIGHT as f64;
    let mut width = (high * (REC_MIN_WIDTH / high).max(ratio)).trunc() as usize;
    let rw;
    if width > REC_MAX_WIDTH {
        width = REC_MAX_WIDTH;
        rw = REC_MAX_WIDTH;
    } else {
        rw = width.min((high * ratio).ceil() as usize);
    }
    let small = resize(img, rw, REC_HEIGHT);
    let plane = width * REC_HEIGHT;
    // zero after normalizing is mid-gray, which is what PaddleX pads with
    let mut t = vec![0f32; 3 * plane];
    let table: Vec<f32> = (0..256).map(|v| ((v as f64 / 255.0 - 0.5) / 0.5) as f32).collect();
    for y in 0..REC_HEIGHT {
        for x in 0..rw {
            for c in 0..3 {
                t[c * plane + y * width + x] = table[small.data[(y * rw + x) * 3 + c] as usize];
            }
        }
    }
    let out = rec.run([1, 3, REC_HEIGHT, width], t, stop)?;
    let bad = "the text reader answered in a shape it should not";
    let o = out.first().ok_or(bad)?;
    let [_, steps, classes] = o.dims[..] else { return Err(bad.into()) };
    if classes == 0 || o.data.len() < steps * classes {
        return Err(bad.into());
    }
    let mut picked = Vec::new();
    let mut prev = usize::MAX;
    for (i, row) in o.data.chunks_exact(classes).take(steps).enumerate() {
        let (mut best, mut bv) = (0, f32::NEG_INFINITY);
        for (k, &v) in row.iter().enumerate() {
            if v > bv {
                bv = v;
                best = k;
            }
        }
        if best != prev && best != 0 {
            picked.push(Picked { ch: chars.get(best).cloned().unwrap_or_default(), p: bv as f64, t: i });
        }
        prev = best;
    }
    // time step i covers input columns i*W/T to (i+1)*W/T
    let step = width as f64 / steps.max(1) as f64;
    Ok(Line { picked, px_per_step: step * (w / rw as f64), width: w, step_heights: step / high })
}

/// The four one-character unit signs spelled out; a full compatibility fold would also turn `m²` into `m2`.
fn spell_units(s: &str) -> String {
    s.replace('\u{2103}', "\u{b0}C").replace('\u{2109}', "\u{b0}F").replace('\u{212a}', "K").replace('\u{212b}', "\u{c5}")
}

/// What was read in a region. Confidence is 0 to 100; each word's box is in the region's own pixels.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    pub text: String,
    pub confidence: f64,
    pub words: Vec<OcrWord>,
}

/// `detector_boxes`: the caller has already isolated and margined the text, so the finder's own boxes are read
/// unpadded, one by one.
pub fn read_pixels(det: &mut Model, rec: &mut Model, chars: &[String], img: &Picture, detector_boxes: bool, stop: &Stop) -> Result<Reading, String> {
    let (iw, ih) = (img.width, img.height);
    let inner = to_bgr(img);
    let p = if detector_boxes { 0 } else { js::round(PAD_FRACTION * iw.min(ih) as f64) as usize };
    let page = if p == 0 {
        inner
    } else {
        let (w, h) = (iw + 2 * p, ih + 2 * p);
        let mut data = vec![255u8; w * h * 3];
        for (y, line) in inner.data.chunks_exact(iw * 3).enumerate() {
            let at = ((y + p) * w + p) * 3;
            data[at..at + iw * 3].copy_from_slice(line);
        }
        Bgr { data, width: w, height: h }
    };
    let mut boxes = detect(det, &page, stop)?;
    if !detector_boxes && iw as f64 / ih as f64 <= REC_MAX_WIDTH as f64 / REC_HEIGHT as f64 {
        boxes = one_line_per_row(boxes, p, iw, ih);
    }
    let mut lines: Vec<String> = Vec::new();
    let mut words: Vec<OcrWord> = Vec::new();
    for b in &boxes {
        let mut line = recognize(rec, chars, &crop(&page, b), stop)?;
        if line.picked.is_empty() {
            continue;
        }
        for c in &mut line.picked {
            c.ch = spell_units(&c.ch);
        }
        lines.push(line.picked.iter().map(|c| c.ch.as_str()).collect());
        let mut flush = |run: &mut Vec<&Picked>| {
            let (Some(first), Some(last)) = (run.first(), run.last()) else { return };
            let hold = |v: f64, hi: usize| (v - p as f64).min(hi as f64).max(0.0);
            words.push(OcrWord {
                text: run.iter().map(|c| c.ch.as_str()).collect(),
                confidence: 100.0 * run.iter().map(|c| c.p).sum::<f64>() / run.len() as f64,
                bbox: WordBox {
                    x0: hold(b.x0 as f64 + line.to_x(first.t), iw),
                    y0: hold(b.y0 as f64, ih),
                    x1: hold(b.x0 as f64 + line.to_x(last.t + 1), iw),
                    y1: hold(b.y1 as f64, ih),
                },
            });
            run.clear();
        };
        let mut run: Vec<&Picked> = Vec::new();
        for c in &line.picked {
            if c.ch == " " {
                flush(&mut run);
                continue;
            }
            if run.last().is_some_and(|l| (c.t - l.t) as f64 * line.step_heights > WORD_GAP_HEIGHTS) {
                flush(&mut run);
            }
            run.push(c);
        }
        flush(&mut run);
    }
    let confidence = if words.is_empty() { 0.0 } else { words.iter().map(|w| w.confidence).sum::<f64>() / words.len() as f64 };
    Ok(Reading { text: lines.join("\n"), confidence, words })
}

/// One row of text is read as one line: the finder says how many rows there are, not where to cut one.
fn one_line_per_row(boxes: Vec<PixelBox>, p: usize, iw: usize, ih: usize) -> Vec<PixelBox> {
    let mut rows: Vec<(f64, f64)> = Vec::new();
    for b in &boxes {
        let (y0, y1) = (b.y0 as f64, b.y1 as f64);
        match rows.iter_mut().find(|r| r.1.min(y1) - r.0.max(y0) >= 0.5 * (r.1 - r.0).min(y1 - y0)) {
            Some(r) => *r = (r.0.min(y0), r.1.max(y1)),
            None => rows.push((y0, y1)),
        }
    }
    match rows[..] {
        // nothing found: the region is still what the user pointed at, so it is read whole
        [] => vec![PixelBox { x0: p, y0: p, x1: p + iw, y1: p + ih }],
        [(top, bottom)] => {
            let m = ROW_MARGIN * (bottom - top);
            let low = |v: Option<usize>| js::round(v.unwrap_or(p) as f64 - m).max(p as f64) as usize;
            let high = |v: Option<usize>, hi: usize| js::round(v.unwrap_or(p) as f64 + m).min((p + hi) as f64) as usize;
            vec![PixelBox {
                x0: low(boxes.iter().map(|b| b.x0).min()),
                y0: low(boxes.iter().map(|b| b.y0).min()),
                x1: high(boxes.iter().map(|b| b.x1).max(), iw),
                y1: high(boxes.iter().map(|b| b.y1).max(), ih),
            }]
        }
        _ => boxes,
    }
    .into_iter()
    .filter(|b| b.x1 > b.x0 && b.y1 > b.y0)
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_resize_to_the_same_size_keeps_every_pixel() {
        let src = Bgr { data: (0..5 * 4 * 3).map(|v| (v * 4) as u8).collect(), width: 5, height: 4 };
        assert_eq!(resize(&src, 5, 4).data, src.data);
    }

    #[test]
    fn two_blobs_on_a_row_come_back_left_to_right() {
        let (w, h) = (64, 32);
        let mut map = vec![0f32; w * h];
        for (x0, y0) in [(40, 8), (4, 10)] {
            for y in y0..y0 + 8 {
                for x in x0..x0 + 16 {
                    map[y * w + x] = 0.9;
                }
            }
        }
        let b = boxes_from_map(&map, w, h, w, h);
        assert_eq!(b.len(), 2);
        assert!(b[0].x0 < b[1].x0, "{b:?}");
    }

    #[test]
    fn a_faint_blob_is_no_text() {
        assert!(boxes_from_map(&vec![0.5; 32 * 32], 32, 32, 32, 32).is_empty());
    }

    #[test]
    fn the_region_is_read_whole_when_nothing_is_found() {
        assert_eq!(one_line_per_row(vec![], 5, 30, 10), vec![PixelBox { x0: 5, y0: 5, x1: 35, y1: 15 }]);
    }

    #[test]
    fn unit_signs_are_spelled_out_and_a_square_is_left_alone() {
        assert_eq!(spell_units("\u{2103} m\u{b2} \u{212b}"), "\u{b0}C m\u{b2} \u{c5}");
    }
}
