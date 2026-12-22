//! Rust port of `engine/drawingPlacement.ts`: where a point of a PDF's DRAWING lands in the working picture.
//!
//! The picture is the page as pdf.js rendered it, then cropped, rotated, flipped and deskewed. A drawn point is
//! placed through both halves in order: page space, by pdf.js's viewport matrix, to the rendered page; then by
//! each recorded edit, in the order made, to the picture. The edits use `image_edit::edit_point_map`, the same
//! function every edit's own point map is, so the record cannot describe a different edit from the one that ran.
//!
//! Seam: the TypeScript takes `projectFile`'s `Provenance`; this takes [`Placement`], the two fields of it that
//! are read (`source.pageTransform` and `edits`). The project-file port will hand them over.

use crate::image_edit::{edit_point_map, ImageEdit};
use crate::pdf_drawing::{Box4, PageDrawing, PageText, Pt};
use plottracer_core::algorithms::find_lines::from_drawing::{PlacedDrawing, PlacedShape};
use plottracer_core::algorithms::find_lines::geom::js;
use plottracer_core::algorithms::find_lines::ink::Box as IBox;

/// The part of a figure's provenance placement reads: pdf.js's viewport matrix for the page render (None when
/// the figure did not come from a PDF page whose render was recorded) and the image edits since, in order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Placement {
    pub page_transform: Option<[f64; 6]>,
    pub edits: Vec<ImageEdit>,
}

/// A point in the image before the first edit to the same point in the picture now.
pub fn place_through_edits(edits: &[ImageEdit], p: (f64, f64)) -> (f64, f64) {
    edits.iter().fold(p, |at, e| edit_point_map(e, at.0, at.1))
}

/// A point in PDF page space to the working picture, or None when no page render was recorded.
pub fn page_to_image(prov: &Placement, p: Pt) -> Option<(f64, f64)> {
    let m = prov.page_transform?;
    let rendered = (m[0] * p[0] + m[2] * p[1] + m[4], m[1] * p[0] + m[3] * p[1] + m[5]);
    Some(place_through_edits(&prov.edits, rendered))
}

fn box_through(prov: &Placement, b: &Box4) -> IBox {
    let q = [[b[0], b[1]], [b[2], b[1]], [b[0], b[3]], [b[2], b[3]]].map(|p| page_to_image(prov, p).unwrap());
    IBox {
        x0: js::min_of(q.iter().map(|p| p.0)),
        y0: js::min_of(q.iter().map(|p| p.1)),
        x1: js::max_of(q.iter().map(|p| p.0)),
        y1: js::max_of(q.iter().map(|p| p.1)),
    }
}

/// Colors as 0-255, as the picture's are, so a color picked off the picture compares like for like: a color
/// with any channel above 1 is taken as already 0-255.
fn to255(c: &[f64; 3]) -> [f64; 3] {
    let big = c.iter().any(|&v| v > 1.0);
    c.map(|v| js::round(if big { v } else { v * 255.0 }))
}

/// The page's drawing and text boxes placed in the working picture, for Find lines to read. None when the page
/// render was not recorded. Every recorded edit is an isometry, so one scale (picture px per point) holds.
pub fn place_drawing(prov: &Placement, drawing: &PageDrawing, text: &[Box4]) -> Option<PlacedDrawing> {
    let m = prov.page_transform?;
    let at = |p: &Pt| -> Pt {
        let q = page_to_image(prov, *p).unwrap();
        [q.0, q.1]
    };
    let px_per_pt = js::hypot2(m[0], m[1]);
    Some(PlacedDrawing {
        shapes: drawing
            .shapes
            .iter()
            .map(|s| PlacedShape {
                subs: s.subs.iter().map(|sp| sp.iter().map(at).collect()).collect(),
                stroked: s.stroked,
                filled: s.filled,
                stroke: to255(&s.stroke),
                fill: to255(&s.fill),
                line_width: s.line_width * px_per_pt,
                dash: s.dash.clone(),
                clip: s.clip.as_ref().map(|c| box_through(prov, c)),
                confidence: None,
            })
            .collect(),
        text: text.iter().map(|b| box_through(prov, b)).collect(),
        px_per_pt,
    })
}

/// A piece of the page's text placed in the working picture: its box and font size, picture px.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedText {
    pub str: String,
    pub r#box: IBox,
    pub size: f64,
    /// How sure the reader is of `str`, 0 to 100; None for a PDF's own text, which is exact.
    pub confidence: Option<f64>,
    /// Other reads of the same text (the crop turned, enlarged), tried when `str` does not fit its neighbors;
    /// None for a PDF's own text.
    pub alternatives: Option<Vec<String>>,
}

/// The page's text pieces placed in the working picture; empty when the page render was not recorded.
pub fn place_text_items(prov: &Placement, items: &[PageText]) -> Vec<PlacedText> {
    let Some(m) = prov.page_transform else { return Vec::new() };
    let px_per_pt = js::hypot2(m[0], m[1]);
    items
        .iter()
        .map(|t| PlacedText { str: t.str.clone(), r#box: box_through(prov, &t.r#box), size: t.size * px_per_pt, confidence: None, alternatives: None })
        .collect()
}

/// The matrix for pdf.js to redraw a region of the picture SHARP. pdf.js draws page point q at T(unit(q)); the
/// picture shows q at `page_to_image(q)`; the sharp canvas covers `region` at `scale` canvas pixels per picture
/// pixel. Every recorded edit is affine, so T is too, and three points fix it. None without a page render or with
/// a singular `unit`. `region` is (x, y, width, height); only its origin is used.
pub fn sharp_render_transform(prov: &Placement, unit: [f64; 6], region: (f64, f64, f64, f64), scale: f64) -> Option<[f64; 6]> {
    prov.page_transform?;
    let [a, b, c, d, e, f] = unit;
    let det = a * d - b * c;
    // `!det`: zero and NaN both refuse
    if det == 0.0 || det.is_nan() {
        return None;
    }
    let to_canvas = |u: [f64; 2]| -> [f64; 2] {
        let (x, y) = (u[0] - e, u[1] - f);
        let q = [(d * x - c * y) / det, (-b * x + a * y) / det];
        let p = page_to_image(prov, q).unwrap();
        [scale * (p.0 - region.0), scale * (p.1 - region.1)]
    };
    let o = to_canvas([0.0, 0.0]);
    let ux = to_canvas([1.0, 0.0]);
    let uy = to_canvas([0.0, 1.0]);
    Some([ux[0] - o[0], ux[1] - o[1], uy[0] - o[0], uy[1] - o[1], o[0], o[1]])
}
