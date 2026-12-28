//! Documents of pages: a PDF, or a TIFF of one page or many (`openPdf`, `goToPdfPage` and
//! `getAnotherFigureFromSource` in `Workspace.tsx`). A page is a picture to capture a figure from; the document stays
//! open behind it, so that the next page is only drawn, not read again. Pages are drawn off the drawing thread.

use crate::app::PlotTracerApp;
use crate::documents::{Arrived, Wanted};
use crate::figures::PageOrigin;
use crate::raster::Raster;
use crate::workspace::{AfterDiscard, Confirm, Workspace};
use plottracer_engine::pdf_detect::{paged_document_format, PagedFormat};
use plottracer_engine::project_save_inputs::SourceDocument;
use plottracer_pdf::tiff_pages::TiffFile;
use plottracer_pdf::PdfFile;
use std::sync::Arc;

/// The document's own bytes, shared with the project that keeps them.
struct Bytes(Arc<SourceDocument>);

impl AsRef<[u8]> for Bytes {
    fn as_ref(&self) -> &[u8] {
        &self.0.bytes
    }
}

enum Pages {
    Pdf(PdfFile),
    Tiff(TiffFile),
}

/// An open document of pages.
pub struct PagedFile {
    pub source: Arc<SourceDocument>,
    pages: Pages,
}

fn kind_of(source: &SourceDocument) -> &'static str {
    if paged_document_format(&source.bytes) == Some(PagedFormat::Tiff) { "TIFF" } else { "PDF" }
}

impl PagedFile {
    pub fn open(source: Arc<SourceDocument>) -> Result<PagedFile, String> {
        let bytes = Bytes(source.clone());
        let pages = match paged_document_format(&source.bytes) {
            Some(PagedFormat::Tiff) => Pages::Tiff(TiffFile::open(bytes)?),
            _ => Pages::Pdf(PdfFile::open(bytes)?),
        };
        Ok(PagedFile { source, pages })
    }

    pub fn count(&self) -> usize {
        match &self.pages {
            Pages::Pdf(f) => f.page_count(),
            Pages::Tiff(f) => f.page_count(),
        }
    }

    pub fn pdf(&self) -> Option<&PdfFile> {
        if let Pages::Pdf(f) = &self.pages { Some(f) } else { None }
    }

    /// Page `n`, counted from 1.
    fn page(&self, n: usize) -> Result<(Raster, PageOrigin), String> {
        let (raster, page_transform) = match &self.pages {
            Pages::Pdf(f) => {
                let p = f.picture(n)?;
                (Raster { rgba: p.rgba, width: p.width, height: p.height }, Some(p.page_transform))
            }
            Pages::Tiff(f) => {
                let p = f.picture(n)?;
                (Raster { rgba: p.rgba, width: p.width, height: p.height }, None)
            }
        };
        Ok((raster, PageOrigin { name: self.source.name.clone(), page: n, page_transform }))
    }
}

/// What a page that was drawn is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageFor {
    /// A document just opened.
    Opened,
    /// Another page of it, in place of the one shown.
    Turned,
    /// Another figure beside those there are.
    Another,
    /// A document just opened, as another figure beside those there are.
    Beside,
}

pub struct ArrivedPage {
    pub file: Arc<PagedFile>,
    raster: Raster,
    origin: PageOrigin,
    pub what: PageFor,
}

/// Pages tried before a document counts as one that cannot be drawn.
const MOST_TRIED: usize = 20;

/// Open a PDF or a TIFF at its first page.
pub fn open(bytes: Vec<u8>, name: String) -> Arrived {
    let source = Arc::new(SourceDocument { name: (!name.is_empty()).then_some(name), bytes });
    let kind = kind_of(&source);
    first_page(source, PageFor::Opened).unwrap_or_else(|why| Arrived::Refused(format!("Could not open that {kind}. {why}").trim_end().to_string()))
}

fn first_page(source: Arc<SourceDocument>, what: PageFor) -> Result<Arrived, String> {
    let file = Arc::new(PagedFile::open(source)?);
    first_drawn(file, what)
}

/// The first page that can be drawn: one bad page must not keep the rest of a document shut.
fn first_drawn(file: Arc<PagedFile>, what: PageFor) -> Result<Arrived, String> {
    let mut why = None;
    for page in 1..=file.count().min(MOST_TRIED) {
        match file.page(page) {
            Ok((raster, origin)) => return Ok(Arrived::Page(Box::new(ArrivedPage { file, raster, origin, what }))),
            Err(e) => why = why.or(Some(e)),
        }
    }
    Err(why.unwrap_or_else(|| "It has no pages.".into()))
}

/// The pages the bottom bar turns: there from opening a document until another figure or a project is put in hand.
pub struct Pager {
    pub file: Arc<PagedFile>,
    pub page: usize,
}

impl Workspace {
    pub(crate) fn show_page(&mut self, p: ArrivedPage) {
        let ArrivedPage { file, raster, origin, what } = p;
        let page = origin.page;
        let turned = matches!(what, PageFor::Turned);
        match what {
            PageFor::Opened => self.open_source(file.source.clone(), raster, origin),
            PageFor::Turned => self.open_page(raster, origin),
            PageFor::Another => self.another_figure(raster, origin),
            PageFor::Beside => {
                self.figure_beside(Arc::new(raster), String::new());
                self.documents.source = Some(file.source.clone());
                self.show_page_of(origin);
            }
        }
        self.documents.pager = Some(Pager { file, page });
        if page > 1 && !turned {
            let left_out = if page == 2 { "page 1".to_string() } else { format!("pages 1 to {}", page - 1) };
            self.notice = Some(format!("Page {page} is shown: {left_out} could not be drawn."));
        }
    }

    /// To another page of the open document. The figure in hand goes with the page it is on: asked first, when it
    /// holds unsaved work.
    pub fn turn_page(&mut self, page: usize) {
        let Some(p) = &self.documents.pager else { return };
        if page < 1 || page > p.file.count() || page == p.page || self.extraction.busy() {
            return;
        }
        let what = Wanted::TurnPage(page);
        if self.page_turn_loses_work() {
            self.confirm = Some(Confirm::Discard(Box::new(AfterDiscard::Do(what))));
        } else {
            self.documents.wanted = Some(what);
        }
    }
}

impl PlotTracerApp {
    pub(crate) fn draw_page(&mut self, ctx: &egui::Context, page: usize) {
        let Some(file) = self.w.documents.pager.as_ref().map(|p| p.file.clone()) else { return };
        self.send_out(ctx, move || match file.page(page) {
            Ok((raster, origin)) => Arrived::Page(Box::new(ArrivedPage { file, raster, origin, what: PageFor::Turned })),
            Err(_) => Arrived::Refused("Could not render that PDF page.".into()),
        });
    }

    /// "+ Extract another graph": page 1 of the document the figure in hand came from.
    pub(crate) fn extract_another(&mut self, ctx: &egui::Context) {
        let Some(source) = self.w.documents.source.clone() else { return };
        if self.w.extraction.busy() {
            return;
        }
        let open = self.w.documents.pager.as_ref().map(|p| p.file.clone()).filter(|f| Arc::ptr_eq(&f.source, &source));
        self.send_out(ctx, move || {
            let kind = kind_of(&source);
            let page = match open {
                Some(file) => first_drawn(file, PageFor::Another),
                None => first_page(source, PageFor::Another),
            };
            page.unwrap_or_else(|_| Arrived::Refused(format!("Could not reopen the source {kind}.")))
        });
    }

    /// The page navigator, in the bottom bar's right to left order; absent for a document of one page.
    pub(crate) fn pager(&mut self, ui: &mut egui::Ui) {
        let Some((page, count)) = self.w.documents.pager.as_ref().map(|p| (p.page, p.file.count())).filter(|(_, n)| *n > 1) else { return };
        let mut go = None;
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let mut step = |ui: &mut egui::Ui, sign: &str, tip: &str, on: bool, to: usize| {
                let r = ui.add_enabled(on, egui::Button::new(egui::RichText::new(sign).size(11.0)).min_size(egui::vec2(22.0, 20.0)));
                crate::widgets::name(ui, &r, tip);
                if r.on_hover_text(tip).on_disabled_hover_text(tip).clicked() {
                    go = Some(to);
                }
            };
            step(ui, "\u{25b6}", "Next PDF page", page < count, page + 1);
            ui.label(egui::RichText::new(format!("Page {page} / {count}")).color(crate::theme::TEXT_LEGEND));
            step(ui, "\u{25c0}", "Previous PDF page", page > 1, page.saturating_sub(1));
        });
        if let Some(n) = go {
            self.w.turn_page(n);
        }
    }
}
