//! A PDF's pages for PlotTracer, in Rust alone: the picture of a page at the size today's app draws it
//! (`ui/src/pdfRender.ts`), a part of it drawn again sharper, and the page's own lines and text, which the engine
//! reads axes, bars and lines from.
//!
//! The pictures are hayro's. The lines and the text come from this crate's own walk through the page's content, so
//! that they are cut and colored as pdf.js 4.10 gives them to the engine; `tests/golden_pdf.rs` compares the two.

mod color;
mod content;
mod drawing;
mod text;
pub mod tiff_pages;

use hayro::hayro_interpret::hayro_syntax::object::{Array, Dict};
use hayro::hayro_interpret::hayro_syntax::page::{Page, Rotation};
use hayro::hayro_interpret::hayro_syntax::{LoadPdfError, Pdf};
use hayro::hayro_interpret::InterpreterSettings;
use hayro::kurbo::Affine;
use hayro::vello_cpu::{self, Pixmap, RenderContext};
use hayro::{render_into, RenderCache, RenderSettings};
use plottracer_engine::drawing_placement::{sharp_render_transform, Placement};
use plottracer_engine::pdf_drawing::{read_drawing, read_text_items, PageDrawing, PageText, PdfTextItem};
use std::sync::Arc;

/// The page's longest side, in pixels.
const TARGET_LONGEST_PX: f64 = 3000.0;
const MIN_SCALE: f64 = 1.0;
const MAX_SCALE: f64 = 6.0;
/// How far up the page tree a page's box is looked for.
const MAX_PARENTS: usize = 64;
/// Past this a picture's sides do not fit the rasterizer.
const MAX_SIDE: f64 = u16::MAX as f64;
/// What a picture may take, as for a page of a TIFF.
const MAX_BYTES: f64 = (1u64 << 30) as f64;

pub struct PdfFile {
    pdf: Pdf,
}

pub struct PagePicture {
    pub rgba: Vec<u8>,
    pub width: usize,
    pub height: usize,
    /// From the page's own space to these pixels.
    pub page_transform: [f64; 6],
}

/// What a page draws and writes, in its own space.
#[derive(Clone, Debug, Default)]
pub struct PageRead {
    pub drawing: PageDrawing,
    pub text: Vec<PageText>,
    pub area: f64,
}

/// pdf.js's viewport: from the page's space (y up) to pixels at a scale.
struct Viewport {
    transform: [f64; 6],
    width: f64,
    height: f64,
}

/// The part of the page that is shown. Read from the file itself: hayro holds the boxes in single precision.
fn view_of(page: &Page<'_>) -> [f64; 4] {
    let own = |key: &str| {
        let mut at = Some(page.raw().clone());
        for _ in 0..MAX_PARENTS {
            let d = at?;
            if let Some(b) = d.get::<Array<'_>>(key) {
                let v: [f64; 4] = b.iter::<f64>().collect::<Vec<f64>>().try_into().ok()?;
                let b = [v[0].min(v[2]), v[1].min(v[3]), v[0].max(v[2]), v[1].max(v[3])];
                return (b[2] > b[0] && b[3] > b[1]).then_some(b);
            }
            at = d.get::<Dict<'_>>("Parent");
        }
        None
    };
    let m = own("MediaBox").unwrap_or([0.0, 0.0, 612.0, 792.0]);
    let c = own("CropBox").unwrap_or(m);
    let b = [m[0].max(c[0]), m[1].max(c[1]), m[2].min(c[2]), m[3].min(c[3])];
    if b[2] > b[0] && b[3] > b[1] { b } else { m }
}

fn viewport(page: &Page<'_>, scale: f64) -> Viewport {
    let v = view_of(page);
    let k = scale * page.raw().get::<f64>("UserUnit").filter(|u| *u > 0.0).unwrap_or(1.0);
    let (cx, cy) = ((v[2] + v[0]) / 2.0, (v[3] + v[1]) / 2.0);
    let (a, b, c, d) = match page.rotation() {
        Rotation::None => (1.0, 0.0, 0.0, -1.0),
        Rotation::Horizontal => (0.0, 1.0, 1.0, 0.0),
        Rotation::Flipped => (-1.0, 0.0, 0.0, 1.0),
        Rotation::FlippedHorizontal => (0.0, -1.0, -1.0, 0.0),
    };
    let (w, h) = ((v[2] - v[0]) * k, (v[3] - v[1]) * k);
    let (ox, oy, width, height) = if a == 0.0 { ((cy - v[1]).abs() * k, (cx - v[0]).abs() * k, h, w) } else { ((cx - v[0]).abs() * k, (cy - v[1]).abs() * k, w, h) };
    Viewport { transform: [a * k, b * k, c * k, d * k, ox - a * k * cx - c * k * cy, oy - b * k * cx - d * k * cy], width, height }
}

impl PdfFile {
    pub fn open(bytes: impl AsRef<[u8]> + Send + Sync + 'static) -> Result<PdfFile, String> {
        let pdf = Pdf::new(Arc::new(bytes)).map_err(|e| match e {
            LoadPdfError::Decryption(_) => "The PDF is locked with a password.",
            LoadPdfError::Invalid => "The file is not a PDF that can be read.",
        })?;
        if pdf.pages().is_empty() {
            return Err("The PDF has no pages.".into());
        }
        Ok(PdfFile { pdf })
    }

    pub fn page_count(&self) -> usize {
        self.pdf.pages().len()
    }

    fn page(&self, n: usize) -> Result<&Page<'_>, String> {
        n.checked_sub(1).and_then(|i| self.pdf.pages().get(i)).ok_or_else(|| format!("The PDF has no page {n}."))
    }

    /// Page `n`, counted from 1, on white.
    pub fn picture(&self, n: usize) -> Result<PagePicture, String> {
        let page = self.page(n)?;
        let unit = viewport(page, 1.0);
        let scale = (TARGET_LONGEST_PX / unit.width.max(unit.height)).clamp(MIN_SCALE, MAX_SCALE);
        let v = viewport(page, scale);
        let (rgba, width, height) = draw(page, v.transform, v.width.ceil(), v.height.ceil())?;
        Ok(PagePicture { rgba, width, height, page_transform: v.transform })
    }

    /// A part of the figure drawn again from the page, `scale` pixels for each of the figure's own, through every
    /// edit made to it since. None when the figure's page was not recorded.
    pub fn region(&self, n: usize, figure: &Placement, region: (f64, f64, f64, f64), scale: f64) -> Result<Option<PagePicture>, String> {
        let page = self.page(n)?;
        let unit = viewport(page, 1.0).transform;
        let Some(m) = sharp_render_transform(figure, unit, region, scale) else { return Ok(None) };
        let t = (Affine::new(m) * Affine::new(unit)).as_coeffs();
        let (rgba, width, height) = draw(page, t, (region.2 * scale).ceil().max(1.0), (region.3 * scale).ceil().max(1.0))?;
        Ok(Some(PagePicture { rgba, width, height, page_transform: t }))
    }

    /// The page's lines, shapes and text. `stop` is asked now and then: once it says so, what was read is returned.
    pub fn read(&self, n: usize, stop: &dyn Fn() -> bool) -> Result<PageRead, String> {
        let page = self.page(n)?;
        let v = view_of(page);
        let (drawing, text) = (self.drawing(page, stop), self.text(page, v, stop));
        Ok(PageRead { drawing, text: read_text_items(&text), area: (v[2] - v[0]) * (v[3] - v[1]) })
    }

    /// The text as it is cut, blank pieces and all: for the comparison with pdf.js.
    #[doc(hidden)]
    pub fn text_items(&self, n: usize) -> Result<Vec<PdfTextItem>, String> {
        let page = self.page(n)?;
        Ok(self.text(page, view_of(page), &|| false))
    }

    fn drawing(&self, page: &Page<'_>, stop: &dyn Fn() -> bool) -> PageDrawing {
        let Some(data) = page.page_stream() else { return PageDrawing::default() };
        let mut w = drawing::Walk::new(stop);
        w.page(data, page.resources());
        read_drawing(&w.out, &drawing::table())
    }

    fn text(&self, page: &Page<'_>, view: [f64; 4], stop: &dyn Fn() -> bool) -> Vec<PdfTextItem> {
        let Some(data) = page.page_stream() else { return Vec::new() };
        let mut w = text::TextWalk::new(view, InterpreterSettings::default(), stop);
        w.page(data, page.resources());
        w.out
    }
}

fn draw(page: &Page<'_>, t: [f64; 6], width: f64, height: f64) -> Result<(Vec<u8>, usize, usize), String> {
    if !(width >= 1.0 && height >= 1.0 && width <= MAX_SIDE && height <= MAX_SIDE && width * height * 4.0 <= MAX_BYTES) {
        return Err(format!("The page is {width} by {height} pixels: too large to draw."));
    }
    let (w, h) = (width as u16, height as u16);
    let mut ctx = RenderContext::new(w, h);
    let cache = RenderCache::new();
    render_into(page, &cache, &InterpreterSettings::default(), &RenderSettings::default(), &mut ctx, Affine::new(t));
    ctx.flush();
    let mut pix = Pixmap::new(w, h);
    let white = vello_cpu::RasterizerSettings { target_init: vello_cpu::TargetInit::Clear(vello_cpu::color::palette::css::WHITE), ..Default::default() };
    ctx.render_with(&mut pix, &mut vello_cpu::Resources::default(), white);
    Ok((pix.data_as_u8_slice().to_vec(), w as usize, h as usize))
}
