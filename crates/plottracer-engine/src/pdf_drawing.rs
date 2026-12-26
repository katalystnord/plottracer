//! Rust port of `engine/pdfDrawing.ts`: a PDF page's DRAWING, read from pdf.js's operator list.
//!
//! pdf.js gives no current transformation matrix with its operators, so this walk keeps its own (save/restore,
//! transform, form XObjects). What comes out is in PDF page space (y up): every painted path as subpaths of
//! points (curves flattened to 8 segments) with its paint, colors, line width, dash and clip box; and every
//! picture painted, as the box its unit square lands on.
//!
//! The operator list arrives as pdf.js hands it over: operator numbers, their arguments as JSON values, and
//! pdf.js's OPS table (name to number), so this crate stays free of pdf.js. pdf.js 4.10's `constructPath`
//! carries `[subOps, coords, minMax]`; a later pdf.js may change that form.

use plottracer_core::algorithms::find_lines::geom::js;
use serde_json::Value;
use std::collections::HashMap;

pub type Pt = [f64; 2];
type Mat = [f64; 6];
/// A box `[x0, y0, x1, y1]`.
pub type Box4 = [f64; 4];

/// pdf.js's operator list: `fn_array[i]` is an operator number, `args_array[i]` its arguments (null for none).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PdfOperatorList {
    pub fn_array: Vec<f64>,
    pub args_array: Vec<Value>,
}

/// pdf.js's OPS table, operator name to number.
pub type PdfOps = HashMap<String, f64>;

#[derive(Clone, Debug, PartialEq)]
pub struct DrawnShape {
    pub subs: Vec<Vec<Pt>>,
    pub stroked: bool,
    pub filled: bool,
    pub stroke: [f64; 3],
    pub fill: [f64; 3],
    /// Line width in page units.
    pub line_width: f64,
    pub dash: Option<Vec<f64>>,
    /// The clip box in force, in page space, or None.
    pub clip: Option<Box4>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlacedPicture {
    /// The box the picture's unit square lands on, in page space.
    pub r#box: Box4,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageDrawing {
    pub shapes: Vec<DrawnShape>,
    pub pictures: Vec<PlacedPicture>,
}

/// `m` times `n`; an entry `n` lacks reads as NaN, as `undefined` does in the TypeScript's arithmetic.
fn mul(m: &Mat, n: &[f64]) -> Mat {
    let n: [f64; 6] = std::array::from_fn(|i| n.get(i).copied().unwrap_or(f64::NAN));
    [
        m[0] * n[0] + m[2] * n[1],
        m[1] * n[0] + m[3] * n[1],
        m[0] * n[2] + m[2] * n[3],
        m[1] * n[2] + m[3] * n[3],
        m[0] * n[4] + m[2] * n[5] + m[4],
        m[1] * n[4] + m[3] * n[5] + m[5],
    ]
}
fn ap(m: &Mat, x: f64, y: f64) -> Pt {
    [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]]
}
/// JavaScript's `Number(v)` on a JSON value: a number as itself, a numeric string parsed, null 0, else NaN.
fn number(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::Null => 0.0,
        Value::Bool(b) => *b as u8 as f64,
        Value::String(s) => plottracer_core::model::math_functions::js::string_to_number(s),
        _ => f64::NAN,
    }
}
fn numbers(v: &Value) -> Vec<f64> {
    v.as_array().map(|a| a.iter().map(number).collect()).unwrap_or_default()
}
fn rgb(a: &Value) -> [f64; 3] {
    let at = |i: usize| a.get(i).map_or(f64::NAN, number);
    [at(0), at(1), at(2)]
}
fn bounds(pts: impl Iterator<Item = Pt> + Clone) -> Box4 {
    [
        js::min_of(pts.clone().map(|p| p[0])),
        js::min_of(pts.clone().map(|p| p[1])),
        js::max_of(pts.clone().map(|p| p[0])),
        js::max_of(pts.map(|p| p[1])),
    ]
}

#[derive(Clone)]
struct State {
    ctm: Mat,
    stroke: [f64; 3],
    fill: [f64; 3],
    lw: f64,
    dash: Option<Vec<f64>>,
    clip: Option<Box4>,
    /// Stroke and fill alpha (the graphics state's CA and ca).
    sa: f64,
    fa: f64,
}

/// A dash array as the TypeScript keeps it: None for an absent or empty one.
fn dash_of(v: Option<&Value>) -> Option<Vec<f64>> {
    let d = v.and_then(|d| d.as_array())?;
    if d.is_empty() { None } else { Some(d.iter().map(number).collect()) }
}

pub fn read_drawing(ops: &PdfOperatorList, table: &PdfOps) -> PageDrawing {
    let op = |name: &str| table.get(name).copied();
    let is = |f: f64, name: &str| op(name) == Some(f);
    let mut st = State { ctm: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], stroke: [0.0; 3], fill: [0.0; 3], lw: 1.0, dash: None, clip: None, sa: 1.0, fa: 1.0 };
    let mut stack: Vec<State> = Vec::new();
    let mut path: Option<Vec<Vec<Pt>>> = None;
    let mut clip_next = false;
    let mut shapes = Vec::new();
    let mut pictures = Vec::new();
    let stroke_names = ["stroke", "closeStroke", "fillStroke", "eoFillStroke", "closeFillStroke", "closeEOFillStroke"];
    let strokes: Vec<f64> = stroke_names.iter().filter_map(|n| op(n)).collect();
    let mut paints = strokes.clone();
    paints.extend(["fill", "eoFill"].iter().filter_map(|n| op(n)));
    let picture_ops: Vec<f64> = ["paintImageXObject", "paintInlineImageXObject", "paintImageXObjectRepeat"].iter().filter_map(|n| op(n)).collect();

    for (i, &f) in ops.fn_array.iter().enumerate() {
        let a = ops.args_array.get(i).unwrap_or(&Value::Null);
        let arg = |k: usize| a.get(k);
        if is(f, "save") {
            stack.push(st.clone());
        } else if is(f, "restore") {
            if let Some(s) = stack.pop() {
                st = s;
            }
        } else if is(f, "transform") {
            st.ctm = mul(&st.ctm, &numbers(a));
        } else if is(f, "paintFormXObjectBegin") {
            stack.push(st.clone());
            if let Some(m) = arg(0).filter(|m| m.is_array()) {
                st.ctm = mul(&st.ctm, &numbers(m));
            }
        } else if is(f, "paintFormXObjectEnd") {
            if let Some(s) = stack.pop() {
                st = s;
            }
        } else if is(f, "setStrokeRGBColor") {
            st.stroke = rgb(a);
        } else if is(f, "setFillRGBColor") {
            st.fill = rgb(a);
        } else if is(f, "setLineWidth") {
            st.lw = arg(0).map_or(f64::NAN, number);
        } else if is(f, "setDash") {
            st.dash = dash_of(arg(0));
        } else if is(f, "setGState") {
            // An ExtGState can set the width, the dash and the alpha too; only those are read.
            for kv in arg(0).and_then(|v| v.as_array()).map(|v| &v[..]).unwrap_or(&[]) {
                let key = kv.get(0).and_then(|k| k.as_str()).unwrap_or("");
                let v = kv.get(1).unwrap_or(&Value::Null);
                match key {
                    "LW" => st.lw = number(v),
                    "D" => st.dash = dash_of(v.get(0)),
                    "CA" => st.sa = number(v),
                    "ca" => st.fa = number(v),
                    _ => {}
                }
            }
        } else if picture_ops.contains(&f) {
            let c = [ap(&st.ctm, 0.0, 0.0), ap(&st.ctm, 1.0, 0.0), ap(&st.ctm, 0.0, 1.0), ap(&st.ctm, 1.0, 1.0)];
            pictures.push(PlacedPicture { r#box: bounds(c.iter().copied()) });
        } else if is(f, "constructPath") {
            let sub = numbers(arg(0).unwrap_or(&Value::Null));
            let c = numbers(arg(1).unwrap_or(&Value::Null));
            let cc = |k: usize| c.get(k).copied().unwrap_or(f64::NAN);
            let mut subs: Vec<Vec<Pt>> = path.take().unwrap_or_default();
            // `cur` is the last subpath, by index
            let mut cur: Option<usize> = if subs.is_empty() { None } else { Some(subs.len() - 1) };
            let mut last: Pt = [0.0, 0.0];
            let mut k = 0usize;
            let ctm = st.ctm;
            let p = |x: f64, y: f64| ap(&ctm, x, y);
            for &o in &sub {
                if is(o, "moveTo") {
                    subs.push(vec![p(cc(k), cc(k + 1))]);
                    cur = Some(subs.len() - 1);
                    last = [cc(k), cc(k + 1)];
                    k += 2;
                } else if is(o, "lineTo") {
                    let ci = *cur.get_or_insert_with(|| {
                        subs.push(Vec::new());
                        subs.len() - 1
                    });
                    subs[ci].push(p(cc(k), cc(k + 1)));
                    last = [cc(k), cc(k + 1)];
                    k += 2;
                } else if is(o, "curveTo") || is(o, "curveTo2") || is(o, "curveTo3") {
                    let (p1, p2, p3);
                    if is(o, "curveTo") {
                        p1 = [cc(k), cc(k + 1)];
                        p2 = [cc(k + 2), cc(k + 3)];
                        p3 = [cc(k + 4), cc(k + 5)];
                        k += 6;
                    } else if is(o, "curveTo2") {
                        p1 = last;
                        p2 = [cc(k), cc(k + 1)];
                        p3 = [cc(k + 2), cc(k + 3)];
                        k += 4;
                    } else {
                        p1 = [cc(k), cc(k + 1)];
                        p2 = [cc(k + 2), cc(k + 3)];
                        p3 = p2;
                        k += 4;
                    }
                    let p0 = last;
                    let ci = *cur.get_or_insert_with(|| {
                        subs.push(vec![p(p0[0], p0[1])]);
                        subs.len() - 1
                    });
                    for s in 1..=8 {
                        let t = s as f64 / 8.0;
                        let u = 1.0 - t;
                        let x = u * u * u * p0[0] + 3.0 * u * u * t * p1[0] + 3.0 * u * t * t * p2[0] + t * t * t * p3[0];
                        let y = u * u * u * p0[1] + 3.0 * u * u * t * p1[1] + 3.0 * u * t * t * p2[1] + t * t * t * p3[1];
                        subs[ci].push(p(x, y));
                    }
                    last = p3;
                } else if is(o, "closePath") {
                    if let Some(ci) = cur {
                        if let Some(&first) = subs[ci].first() {
                            subs[ci].push(first);
                        }
                    }
                } else if is(o, "rectangle") {
                    let (x, y, w, h) = (cc(k), cc(k + 1), cc(k + 2), cc(k + 3));
                    k += 4;
                    subs.push(vec![p(x, y), p(x + w, y), p(x + w, y + h), p(x, y + h), p(x, y)]);
                    cur = Some(subs.len() - 1);
                    last = [x, y];
                }
            }
            path = Some(subs);
        } else if paints.contains(&f) {
            // a paint at alpha 0 leaves no ink, so it is not drawn
            let stroked = strokes.contains(&f) && st.sa > 0.0;
            let filled = !is(f, "stroke") && !is(f, "closeStroke") && st.fa > 0.0;
            if let Some(subs) = path.take() {
                if stroked || filled {
                    shapes.push(DrawnShape {
                        subs,
                        stroked,
                        filled,
                        stroke: st.stroke,
                        fill: st.fill,
                        line_width: st.lw * js::hypot2(st.ctm[0], st.ctm[1]),
                        dash: st.dash.clone(),
                        clip: st.clip,
                    });
                }
            }
        } else if is(f, "clip") || is(f, "eoClip") {
            clip_next = true;
        } else if is(f, "endPath") {
            // A clip: the box of the path that set it, intersected with the one in force.
            if clip_next {
                if let Some(subs) = &path {
                    let mut b = bounds(subs.iter().flatten().copied());
                    if let Some(c) = st.clip {
                        b = [js::max(b[0], c[0]), js::max(b[1], c[1]), js::min(b[2], c[2]), js::min(b[3], c[3])];
                    }
                    st.clip = Some(b);
                }
            }
            clip_next = false;
            path = None;
        }
    }
    PageDrawing { shapes, pictures }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FigureKindName {
    Drawn,
    Picture,
    Partly,
    None,
}

impl FigureKindName {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Drawn => "drawn",
            Self::Picture => "picture",
            Self::Partly => "partly",
            Self::None => "none",
        }
    }
}

/// What the captured figure is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FigureKind {
    pub kind: FigureKindName,
    /// Drawn shapes whose center lies in the figure (a page-sized background left out).
    pub shapes: usize,
    /// Share of the area the figure's shapes and pictures span that pictures cover, 0 to 1.
    pub picture_cover: f64,
}

fn clip_to(b: Box4, w: f64, h: f64) -> Option<Box4> {
    let c = [js::max(0.0, b[0]), js::max(0.0, b[1]), js::min(w, b[2]), js::min(h, b[3])];
    if c[2] > c[0] && c[3] > c[1] { Some(c) } else { None }
}

/// Classify the captured figure, the picture `width` by `height` whose pixels `place` maps page points onto
/// (`drawing_placement::page_to_image`). The rule is the prevalence study's, unchanged, because it was checked by
/// eye and its thresholds are what the published shares mean: picture if cover >= 0.6 and shapes < 40, or shapes
/// < 15 with a picture; drawn if cover < 0.1 and shapes >= 15; none if cover < 0.1 and shapes < 15; partly
/// otherwise. Pictures count from 40 by 40 pt. Cover is measured against the box the figure's GRAPHICS span, so
/// empty margins do not dilute it.
pub fn figure_kind(drawing: &PageDrawing, place: impl Fn(Pt) -> Option<(f64, f64)>, width: f64, height: f64, page_area: f64) -> FigureKind {
    let place_box = |b: Box4| -> Option<Box4> {
        let corners = [[b[0], b[1]], [b[2], b[1]], [b[0], b[3]], [b[2], b[3]]];
        let mut q = Vec::with_capacity(4);
        for c in corners {
            let (x, y) = place(c)?;
            q.push([x, y]);
        }
        Some(bounds(q.into_iter()))
    };
    let mut inside: Vec<Box4> = Vec::new();
    for s in &drawing.shapes {
        let pts: Vec<Pt> = s.subs.iter().flatten().copied().collect();
        if pts.is_empty() {
            continue;
        }
        let pb = bounds(pts.iter().copied());
        if (pb[2] - pb[0]) * (pb[3] - pb[1]) >= 0.9 * page_area {
            continue; // a page-sized background
        }
        let Some((cx, cy)) = place([(pb[0] + pb[2]) / 2.0, (pb[1] + pb[3]) / 2.0]) else { continue };
        if cx < 0.0 || cx > width || cy < 0.0 || cy > height {
            continue;
        }
        if let Some(b) = place_box(pb) {
            inside.push(b);
        }
    }
    let mut pics: Vec<Box4> = Vec::new();
    for p in &drawing.pictures {
        if p.r#box[2] - p.r#box[0] < 40.0 || p.r#box[3] - p.r#box[1] < 40.0 {
            continue;
        }
        if let Some(c) = place_box(p.r#box).and_then(|b| clip_to(b, width, height)) {
            pics.push(c);
        }
    }
    let mut cover = 0.0;
    let mut all: Vec<Box4> = inside.iter().filter_map(|&b| clip_to(b, width, height)).collect();
    all.extend(pics.iter().copied());
    if !pics.is_empty() && !all.is_empty() {
        let gb = [
            js::min_of(all.iter().map(|b| b[0])),
            js::min_of(all.iter().map(|b| b[1])),
            js::max_of(all.iter().map(|b| b[2])),
            js::max_of(all.iter().map(|b| b[3])),
        ];
        const N: usize = 100;
        let mut hit = 0usize;
        for j in 0..N {
            let y = gb[1] + ((j as f64 + 0.5) / N as f64) * (gb[3] - gb[1]);
            for i in 0..N {
                let x = gb[0] + ((i as f64 + 0.5) / N as f64) * (gb[2] - gb[0]);
                if pics.iter().any(|b| x >= b[0] && x <= b[2] && y >= b[1] && y <= b[3]) {
                    hit += 1;
                }
            }
        }
        cover = hit as f64 / (N * N) as f64;
    }
    let n = inside.len();
    let kind = if (cover >= 0.6 && n < 40) || (n < 15 && !pics.is_empty()) {
        FigureKindName::Picture
    } else if cover < 0.1 && n >= 15 {
        FigureKindName::Drawn
    } else if cover < 0.1 {
        FigureKindName::None
    } else {
        FigureKindName::Partly
    };
    FigureKind { kind, shapes: n, picture_cover: cover }
}

/// The line the calibration card shows for a figure's kind, or None (a raster file has no kind).
pub fn figure_kind_line(k: Option<&FigureKind>) -> Option<String> {
    let k = k?;
    match k.kind {
        FigureKindName::Drawn => Some("Drawn as vectors in the PDF: Find lines reads its lines from the drawing.".into()),
        FigureKindName::Picture => Some("A picture inside the PDF: read from its pixels, as any image.".into()),
        FigureKindName::Partly => Some(if k.picture_cover >= 0.6 {
            "Partly a picture: lines and labels are drawn over a picture.".into()
        } else {
            format!(
                "Partly a picture: a picture covers about {}% of the figure; the rest is drawn.",
                js::num_to_string(js::max(10.0, js::round(k.picture_cover * 10.0) * 10.0))
            )
        }),
        FigureKindName::None => None,
    }
}

/// pdf.js `getTextContent` items, the fields used.
#[derive(Clone, Debug, PartialEq)]
pub struct PdfTextItem {
    pub str: String,
    pub transform: [f64; 6],
    pub width: f64,
}

/// A piece of the page's text: its string, its box in page space (a rotated label gets the box of its run), and
/// its font size, points.
#[derive(Clone, Debug, PartialEq)]
pub struct PageText {
    pub str: String,
    pub r#box: Box4,
    pub size: f64,
}

/// JavaScript's `String.prototype.trim` emptiness: only whitespace and line terminators.
fn blank(s: &str) -> bool {
    plottracer_core::model::math_functions::js::trim(s).is_empty()
}

/// The page's text pieces, the empty ones left out.
pub fn read_text_items(items: &[PdfTextItem]) -> Vec<PageText> {
    let mut out = Vec::new();
    for t in items {
        if t.str.is_empty() || blank(&t.str) {
            continue;
        }
        let [a, b, c, d, e, f] = t.transform;
        let h = js::hypot2(c, d);
        let n0 = js::hypot2(a, b);
        // `|| 1`: a zero (or NaN) scale reads as 1
        let n = if n0 == 0.0 || n0.is_nan() { 1.0 } else { n0 };
        let (ux, uy) = (a / n, b / n);
        let q: [Pt; 4] = [
            [e, f],
            [e + ux * t.width, f + uy * t.width],
            [e - uy * h, f + ux * h],
            [e + ux * t.width - uy * h, f + uy * t.width + ux * h],
        ];
        out.push(PageText { str: t.str.clone(), r#box: bounds(q.iter().copied()), size: h });
    }
    out
}

/// The box of each piece of the page's text, in page space.
pub fn read_text_boxes(items: &[PdfTextItem]) -> Vec<Box4> {
    read_text_items(items).into_iter().map(|t| t.r#box).collect()
}
