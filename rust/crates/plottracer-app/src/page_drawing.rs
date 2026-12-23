//! What a figure captured from a PDF is made of: drawn, a picture, or partly each. It is read from the page's own
//! drawing, said on the calibration card, and given to the readers placed on the figure as it stands, through every
//! edit made to it (`pageDrawingRef`, `figureKindText` and the sharp layer in `Workspace.tsx`).
//!
//! The page is read once, off the drawing thread. Placing it again after an edit is done there too.

use crate::app::PlotTracerApp;
use crate::extraction::FigureDrawing;
use crate::paged::PagedFile;
use crate::theme;
use crate::workspace::Workspace;
use egui::{pos2, Color32, ColorImage, Pos2, Rect, TextureHandle, TextureOptions};
use plottracer_core::model::plot_data_format::Json;
use plottracer_engine::drawing_placement::{page_to_image, place_drawing, place_text_items, Placement};
use plottracer_engine::image_edit::{CropRect, ImageEdit, ImageEditOp};
use plottracer_engine::pdf_detect::{paged_document_format, PagedFormat};
use plottracer_engine::pdf_drawing::{figure_kind, figure_kind_line, FigureKindName};
use plottracer_engine::project_file::Provenance;
use plottracer_engine::project_save_inputs::SourceDocument;
use plottracer_pdf::{PagePicture, PageRead};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::Duration;

/// How long the view holds still before the part in view is drawn sharp.
const SETTLED: f64 = 0.25;

/// The figure a reading is about.
#[derive(Clone)]
struct Of {
    source: Arc<SourceDocument>,
    page: usize,
    placement: Placement,
    size: (usize, usize),
    image: u64,
}

impl PartialEq for Of {
    fn eq(&self, o: &Of) -> bool {
        self.same_page(o) && self.placement == o.placement && self.size == o.size && self.image == o.image
    }
}

impl Of {
    fn same_page(&self, o: &Of) -> bool {
        Arc::ptr_eq(&self.source, &o.source) && self.page == o.page
    }

    fn figure(w: &Workspace) -> Option<Of> {
        let source = w.documents.source.clone()?;
        let image = w.image.as_ref()?;
        let from = w.provenance.source.as_ref()?;
        let page = from.page.filter(|p| *p >= 1.0)? as usize;
        from.page_transform?;
        if !w.figure_captured || paged_document_format(&source.bytes) != Some(PagedFormat::Pdf) {
            return None;
        }
        Some(Of { source, page, placement: placement_of(&w.provenance)?, size: (image.width, image.height), image: w.image_revision })
    }
}

/// The page as read, kept while its figure is in hand.
#[derive(Clone)]
struct Page {
    file: Arc<PagedFile>,
    read: Arc<PageRead>,
}

struct Placed {
    line: Option<String>,
    drawing: Option<Arc<FigureDrawing>>,
    page: Page,
}

/// Work on its way; dropping it tells the thread to stop.
struct Job<T> {
    of: Of,
    rx: Receiver<Option<T>>,
    stop: Arc<AtomicBool>,
}

impl<T> Drop for Job<T> {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn start<T: Send + 'static>(of: Of, ctx: &egui::Context, work: impl FnOnce(&Of, &dyn Fn() -> bool) -> Option<T> + Send + 'static) -> Job<T> {
    let (tx, rx) = channel();
    let stop = Arc::new(AtomicBool::new(false));
    let (told, about, ctx) = (stop.clone(), of.clone(), ctx.clone());
    // one that does not start drops the sender: that is an answer too
    let _ = crate::background::start("page", move || {
        let answer = work(&about, &|| told.load(Ordering::Relaxed));
        let _ = tx.send(answer);
        ctx.request_repaint();
    });
    Job { of, rx, stop }
}

struct Sharp {
    of: Of,
    /// What of the figure it covers, in the figure's pixels.
    region: Rect,
    texture: TextureHandle,
}

#[derive(Default)]
pub struct PageDrawings {
    now: Option<(Of, Placed)>,
    /// The figure last asked about, whatever the answer was.
    answered_for: Option<Of>,
    reading: Option<Job<Placed>>,
    sharp: Option<Sharp>,
    sharpening: Option<Job<(PagePicture, Rect)>>,
    /// The view the sharp layer is for, and since when it has held still.
    view: Option<([f64; 4], f64)>,
    /// This view has been drawn, or could not be.
    answered: bool,
}

impl PageDrawings {
    /// "Drawn as vectors in the PDF: ...": what the figure in hand is made of.
    pub fn line(&self) -> Option<&str> {
        self.now.as_ref().and_then(|(_, p)| p.line.as_deref())
    }
}

fn read_and_place(of: &Of, had: Option<Page>, open: Option<Arc<PagedFile>>, stop: &dyn Fn() -> bool) -> Option<Placed> {
    let page = match had {
        Some(p) => p,
        None => {
            let file = open.map_or_else(|| PagedFile::open(of.source.clone()).map(Arc::new), Ok).ok()?;
            let read = Arc::new(file.pdf()?.read(of.page, stop).ok()?);
            Page { file, read }
        }
    };
    if stop() {
        return None;
    }
    let r = &page.read;
    let kind = figure_kind(&r.drawing, |q| page_to_image(&of.placement, q), of.size.0 as f64, of.size.1 as f64, r.area);
    let drawn = matches!(kind.kind, FigureKindName::Drawn | FigureKindName::Partly);
    let drawing = drawn.then(|| {
        let boxes: Vec<_> = r.text.iter().map(|t| t.r#box).collect();
        let placed = place_drawing(&of.placement, &r.drawing, &boxes)?;
        Some(Arc::new(FigureDrawing { placed, text: place_text_items(&of.placement, &r.text) }))
    });
    Some(Placed { line: figure_kind_line(Some(&kind)), drawing: drawing.flatten(), page })
}

impl PlotTracerApp {
    /// Once a frame: read the page of a figure just captured, and place its drawing again after an edit.
    pub(crate) fn follow_page_drawing(&mut self, ctx: &egui::Context) {
        let of = Of::figure(&self.w);
        let d = &mut self.page_drawings;
        if d.reading.as_ref().is_some_and(|j| Some(&j.of) != of.as_ref()) {
            d.reading = None;
        }
        match d.reading.as_ref().map(|j| j.rx.try_recv()) {
            Some(Ok(answer)) => {
                if let Some(j) = d.reading.take() {
                    // a page that cannot be read is a figure read from its pixels, as any image
                    let of = j.of.clone();
                    d.now = answer.map(|p| (of, p));
                    d.answered_for = Some(j.of.clone());
                }
            }
            Some(Err(TryRecvError::Disconnected)) => {
                d.answered_for = d.reading.take().map(|j| j.of.clone());
                d.now = None;
            }
            _ => {}
        }
        let settled = d.now.as_ref().map(|(o, _)| o) == of.as_ref() || (d.now.is_none() && d.answered_for == of);
        if !settled {
            match of {
                None => {
                    d.now = None;
                    d.answered_for = None;
                }
                Some(of) if d.reading.is_none() => {
                    let same = d.now.as_ref().filter(|(o, _)| o.same_page(&of));
                    let had = same.map(|(_, p)| p.page.clone());
                    if had.is_none() {
                        d.now = None;
                    }
                    let open = self.w.documents.pager.as_ref().map(|p| p.file.clone()).filter(|f| Arc::ptr_eq(&f.source, &of.source));
                    d.reading = Some(start(of, ctx, move |of, stop| read_and_place(of, had, open, stop)));
                }
                Some(_) => {}
            }
        }
        // only the drawing of the figure as it stands now is given out: one of before an edit lies beside it
        let current = Of::figure(&self.w);
        let d = &self.page_drawings;
        let drawing = d.now.as_ref().filter(|(o, _)| Some(o) == current.as_ref()).and_then(|(_, p)| p.drawing.clone());
        let given = &mut self.w.extraction.inputs.drawing;
        if given.as_ref().map(Arc::as_ptr) != drawing.as_ref().map(Arc::as_ptr) {
            *given = drawing;
        }
        self.sharpen(ctx, current);
    }

    /// Zoomed in past the picture's own size, the part in view is drawn again from the PDF at the screen's
    /// resolution. It is only looked at: every reader reads the picture's own pixels.
    fn sharpen(&mut self, ctx: &egui::Context, of: Option<Of>) {
        let d = &mut self.page_drawings;
        let now = ctx.input(|i| i.time);
        let v = self.w.view;
        let ready = of.filter(|of| v.scale > 1.0 && self.w.image_editing.angle == 0.0 && d.now.as_ref().is_some_and(|(o, p)| o == of && p.drawing.is_some()));
        let Some(of) = ready else {
            (d.sharp, d.sharpening, d.view) = (None, None, None);
            return;
        };
        if d.sharp.as_ref().is_some_and(|s| s.of != of) {
            d.sharp = None;
        }
        let view = [v.scale, v.offset_x, v.offset_y, self.w.canvas_size.0 + self.w.canvas_size.1 * 1e-5];
        let since = match d.view {
            Some((was, since)) if was == view => since,
            _ => {
                d.view = Some((view, now));
                d.sharpening = None;
                d.answered = false;
                now
            }
        };
        match d.sharpening.as_ref().map(|j| j.rx.try_recv()) {
            Some(Ok(answer)) => {
                d.sharpening = None;
                d.answered = true;
                // the last sharp part stays when this one could not be drawn: it lies where it belongs
                if let Some((p, region)) = answer {
                    let picture = ColorImage::from_rgba_unmultiplied([p.width, p.height], &p.rgba);
                    d.sharp = Some(Sharp { of, region, texture: ctx.load_texture("figure-sharp", picture, TextureOptions::LINEAR) });
                }
                return;
            }
            Some(Err(TryRecvError::Disconnected)) => {
                d.sharpening = None;
                d.answered = true;
                return;
            }
            Some(Err(TryRecvError::Empty)) => return,
            None if d.answered => return,
            None => {}
        }
        if now - since < SETTLED {
            ctx.request_repaint_after(Duration::from_secs_f64(SETTLED - (now - since)));
            return;
        }
        let Some((x, y, w, h)) = self.w.view_image_rect() else { return };
        let Some(file) = d.now.as_ref().map(|(_, p)| p.page.file.clone()) else { return };
        let most = ctx.input(|i| i.max_texture_side) as f64;
        let scale = (v.scale * f64::from(ctx.pixels_per_point())).min(most / w.max(h) as f64);
        d.sharpening = Some(start(of, ctx, move |of, _| {
            let part = (x as f64, y as f64, w as f64, h as f64);
            let p = file.pdf()?.region(of.page, &of.placement, part, scale).ok()??;
            Some((p, Rect::from_min_size(pos2(x as f32, y as f32), egui::vec2(w as f32, h as f32))))
        }));
    }

    /// The part in view, sharp, over the picture.
    pub(crate) fn sharp_part(&self) -> Option<(egui::TextureId, Rect)> {
        self.page_drawings.sharp.as_ref().map(|s| (s.texture.id(), s.region))
    }

    /// What the figure is made of, on the calibration card.
    pub(crate) fn figure_kind_note(&self, ui: &mut egui::Ui) {
        if let Some(line) = self.page_drawings.line() {
            ui.label(egui::RichText::new(line).size(theme::SMALL).color(theme::TEXT_SECONDARY));
        }
    }
}

/// Paint a sharp part over the figure. `at`: from the figure's pixels to the screen.
pub(crate) fn paint_sharp(p: &egui::Painter, part: Option<(egui::TextureId, Rect)>, at: impl Fn((f64, f64)) -> Pos2) {
    let Some((id, r)) = part else { return };
    let to = |x: f32, y: f32| at((f64::from(x), f64::from(y)));
    p.image(id, Rect::from_two_pos(to(r.left(), r.top()), to(r.right(), r.bottom())), Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
}

/// Where a page's points lie on the figure now: the page as it was drawn, then every edit since. None when an edit
/// is of a kind this cannot follow.
fn placement_of(p: &Provenance) -> Option<Placement> {
    let edits = p.edits.iter().flatten().map(edit_of).collect::<Option<Vec<_>>>()?;
    Some(Placement { page_transform: p.source.as_ref()?.page_transform, edits })
}

/// The edit a provenance entry records: `image_edits.rs`'s `edit_json`, backward.
fn edit_of(j: &Json) -> Option<ImageEdit> {
    let n = |o: &Json, k: &str| if let Some(Json::Num(v)) = o.get(k) { Some(*v) } else { None };
    let (from_width, from_height) = (n(j, "fromWidth")?, n(j, "fromHeight")?);
    let Some(Json::Str(kind)) = j.get("kind") else { return None };
    match kind.as_str() {
        "crop" => {
            let r = j.get("rect")?;
            let rect = CropRect { x: n(r, "x")?, y: n(r, "y")?, width: n(r, "width")?, height: n(r, "height")? };
            Some(ImageEdit::Crop { from_width, from_height, rect })
        }
        "rotate" => Some(ImageEdit::Rotate { deg: n(j, "deg")?, from_width, from_height }),
        k => ImageEditOp::parse(k).map(|op| ImageEdit::Op { op, from_width, from_height }),
    }
}
