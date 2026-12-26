//! The bubbles of a bubble chart: found on the picture, placed by a click or a drag, ringed on the figure, and their size
//! key on the Legend card. Cases: docs/v3.3-bubble-cases.md.

use crate::app::PlotTracerApp;
use crate::extraction::RunKind;
use crate::overlays::{BoxDrag, Mark, Overlay, Radius, TextMark};
use crate::raster::Raster;
use crate::series_panel::field;
use crate::theme;
use crate::widgets::name;
use crate::workspace::Workspace;
use egui::{vec2, Align2, Id, RichText, Stroke, Ui};
use plottracer_core::algorithms::circles::{find_circles, line_color, Circle};
use plottracer_core::algorithms::find_lines::ink::Rgb;
use plottracer_core::algorithms::line_style::paper_colour;
use plottracer_core::algorithms::sample_pixel::PixelSource;
use plottracer_core::model::math_functions::js;
use plottracer_core::model::plot_data_format::{KeyBubble, NotDataRegion};
use plottracer_engine::auto_extract::SAME_INK;
use plottracer_engine::bubbles::read_size_key;
use plottracer_engine::calibration_session::DataPointClickResult;
use plottracer_engine::data_area::DataArea;
use plottracer_engine::image_edit::CropRect;
use plottracer_engine::legend_read::OcrWord;
use plottracer_engine::tool_mode::ToolMode;
use std::sync::Arc;

/// A bubble narrower than this, in pixels, is not told from other small things.
const NARROWEST: f64 = 7.0;

/// The bubbles of a picture, and what they were asked of: the picture, and where it was searched.
#[derive(Default)]
pub struct Seen {
    of: Vec<u64>,
    found: Arc<Vec<Circle>>,
    /// The words printed on the picture were asked for too.
    read: bool,
}

fn far(a: &Rgb, b: &Rgb) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()
}

/// Every circle with its middle in the box. One with nothing in it has the color of its line.
fn circles_in(img: &Raster, area: (f64, f64, f64, f64)) -> Vec<Circle> {
    let source = PixelSource { data: &img.rgba, width: img.width, height: img.height };
    let paper = paper_colour(&img.rgba, img.width, img.height);
    let mut found = find_circles(&source, area, (NARROWEST / 2.0, area.2.min(area.3) / 2.0));
    for c in &mut found {
        if far(&c.color, &paper) < SAME_INK / 2.0 {
            c.color = line_color(&source, c);
        }
    }
    found
}

/// The colors of the bubbles, each once, that of most bubbles first.
pub(crate) fn bubble_colors(found: &[Circle]) -> Vec<Rgb> {
    let mut seen: Vec<(Rgb, usize)> = Vec::new();
    for c in found {
        match seen.iter_mut().find(|s| far(&s.0, &c.color) <= SAME_INK) {
            Some(s) => s.1 += 1,
            None => seen.push((c.color, 1)),
        }
    }
    seen.sort_by_key(|s| std::cmp::Reverse(s.1));
    seen.into_iter().map(|s| s.0).collect()
}

/// A round letter or digit of a printed word is no bubble.
fn printed(c: &Circle, words: &[OcrWord]) -> bool {
    let word = |w: &&OcrWord| w.text.chars().filter(|c| c.is_alphanumeric()).count() > 1;
    words.iter().filter(word).any(|w| c.x > w.bbox.x0 && c.x < w.bbox.x1 && c.y > w.bbox.y0 && c.y < w.bbox.y1 && 2.0 * c.r <= 1.2 * (w.bbox.y1 - w.bbox.y0))
}

impl Workspace {
    pub(crate) fn reads_bubbles(&self) -> bool {
        self.session.records_bubbles()
    }

    /// Every bubble in the data area, whatever its color, without the letters printed on them.
    pub(crate) fn bubbles_read(&mut self, img: &Raster) -> Arc<Vec<Circle>> {
        let found = self.bubbles_seen();
        // no label is printed larger than this
        if !found.iter().any(|c| c.r < 15.0) || self.extraction.bubbles.read {
            return found;
        }
        let r = self.search_region().map_or(CropRect { x: 0.0, y: 0.0, width: img.width as f64, height: img.height as f64 }, |r| CropRect { x: r.x, y: r.y, width: r.width, height: r.height });
        let words = self.extraction.inputs.readers.as_ref().and_then(|k| k.words(img, &r, false).ok()).unwrap_or_default();
        let kept = Arc::new(found.iter().filter(|c| !printed(c, &words)).cloned().collect::<Vec<_>>());
        self.extraction.bubbles.found = kept.clone();
        self.extraction.bubbles.read = true;
        kept
    }

    fn bubbles_on(&self, img: &Raster) -> Vec<Circle> {
        let r = self.search_region().map_or((0.0, 0.0, img.width as f64, img.height as f64), |r| (r.x, r.y, r.width, r.height));
        circles_in(img, r)
    }

    /// The same, looked for once for each picture and place.
    fn bubbles_seen(&mut self) -> Arc<Vec<Circle>> {
        let mut of = vec![self.image_revision];
        of.extend(self.search_region().iter().flat_map(|r| [r.x, r.y, r.width, r.height]).map(f64::to_bits));
        of.extend(self.session.get_not_data_regions().iter().flat_map(|r| [r.x, r.y, r.width, r.height]).map(f64::to_bits));
        if self.extraction.bubbles.of != of {
            let found = self.reading_image().map(|i| self.bubbles_on(&i)).unwrap_or_default();
            self.extraction.bubbles = Seen { of, found: Arc::new(found), read: false };
        }
        self.extraction.bubbles.found.clone()
    }

    /// The bubbles of a color. `others`: the colors of the other series read with it, each bubble going to the nearest.
    pub(crate) fn trace_bubbles(&mut self, img: &Raster, target: Rgb) -> Result<(String, bool), String> {
        let tolerance = self.extraction.inputs.tolerance;
        let others = std::mem::take(&mut self.extraction.other_bubbles);
        // where bubbles lie over each other their colors change: told from a few known ones, they may be further off
        let most = if others.is_empty() { tolerance } else { 2.0 * tolerance };
        let mine = |c: &&Circle| {
            let off = far(&c.color, &target);
            off <= most && others.iter().all(|o| far(&c.color, o) >= off)
        };
        let found = self.bubbles_read(img);
        let mine: Vec<Circle> = found.iter().filter(mine).cloned().collect();
        self.extraction.other_bubbles = others;
        if mine.is_empty() {
            return Err("No bubble of this color was found - pick the color inside a bubble, or click each bubble with Place points.".into());
        }
        let mut n = 0;
        for c in mine {
            if self.bubble_at(c.x, c.y, self.session.get_active_dataset_index()).is_none() {
                self.session.add_bubble(c.x, c.y, Some(2.0 * c.r));
                n += 1;
            }
        }
        Ok((format!("Placed {n} bubble{}, each by its middle and its width.{}", if n == 1 { "" } else { "s" }, self.no_key_yet()), true))
    }

    /// What is still missing for sizes.
    pub(crate) fn no_key_yet(&self) -> &'static str {
        if self.session.size_scale().is_some() { "" } else { " Mark the size key (Legend) to read their sizes." }
    }

    /// The point of a series that stands in the middle of a bubble there.
    fn bubble_at(&self, x: f64, y: f64, series: usize) -> Option<usize> {
        self.session.all_series().get(series)?.all_points().iter().position(|p| (p.x - x).hypot(p.y - y) < 1.5)
    }

    /// A click on the figure: the bubble under it, or a point alone where none is seen.
    pub(crate) fn place_bubble(&mut self, x: f64, y: f64) -> DataPointClickResult {
        let seen = self.bubbles_seen();
        let off = |c: &Circle| (c.x - x).hypot(c.y - y) / c.r;
        // of bubbles over each other, the one whose middle is nearest for its width
        let under = seen.iter().filter(|c| off(c) <= 1.05).min_by(|a, b| off(a).total_cmp(&off(b)));
        let Some(c) = under else { return self.session.add_bubble(x, y, None) };
        if let Some(i) = self.bubble_at(c.x, c.y, self.session.get_active_dataset_index()) {
            // recorded already: it is shown, not recorded twice
            self.active_point = Some(i);
            return DataPointClickResult::Ignored;
        }
        self.session.add_bubble(c.x, c.y, Some(2.0 * c.r))
    }

    /// A drag from one side of a bubble to the other; a click is a click.
    pub(crate) fn bubble_dragged(&mut self, b: BoxDrag) {
        let (dx, dy) = ((b.to.0 - b.from.0).abs(), (b.to.1 - b.from.1).abs());
        let wide = dx.max(dy);
        if wide < 3.0 {
            return self.place_point(b.to.0, b.to.1);
        }
        if self.session.add_bubble((b.from.0 + b.to.0) / 2.0, (b.from.1 + b.to.1) / 2.0, Some(wide)) == DataPointClickResult::PointAdded {
            self.active_point = self.session.get_data_points().len().checked_sub(1);
            self.canvas.picked = None;
            self.commit();
        }
    }

    // ---------------------------------------------------------------- the size key

    /// The circles in a box and the numbers printed at them.
    fn key_in(&self, r: &DataArea) -> Result<Vec<KeyBubble>, String> {
        let img = self.image.clone().ok_or("Load an image first.")?;
        let words = match &self.extraction.inputs.readers {
            Some(readers) => readers.words(&img, &CropRect { x: r.x, y: r.y, width: r.width, height: r.height }, false)?,
            None => Vec::new(),
        };
        let circles: Vec<(f64, f64, f64)> = circles_in(&img, (r.x, r.y, r.width, r.height)).iter().filter(|c| !printed(c, &words)).map(|c| (c.x, c.y, c.r)).collect();
        let words: Vec<(String, [f64; 4])> = words.into_iter().map(|w| (w.text, [w.bbox.x0, w.bbox.y0, w.bbox.x1, w.bbox.y1])).collect();
        Ok(read_size_key(&circles, &words))
    }

    /// Read the key in the box dragged round it, and mask it: its circles are no data.
    pub(crate) fn read_key_box(&mut self, r: DataArea) -> bool {
        match self.key_in(&r) {
            Err(e) => self.extraction.said.refusal = Some(e),
            Ok(key) if key.is_empty() => self.extraction.said.refusal = Some("No circles were found in that box - drag it round the size key, its circles and the numbers beside them.".into()),
            Ok(key) => {
                self.take_key(&key, &r);
                return true;
            }
        }
        false
    }

    pub(crate) fn take_key(&mut self, key: &[KeyBubble], r: &DataArea) {
        let inside = |n: &NotDataRegion, x: f64, y: f64| x >= n.x && x <= n.x + n.width && y >= n.y && y <= n.y + n.height;
        let mut masks = self.session.get_not_data_regions();
        // the box of the key before it goes with it
        masks.retain(|n| n.legend || !self.session.get_size_key().iter().any(|k| inside(n, k.x, k.y)));
        let new = NotDataRegion { x: r.x, y: r.y, width: r.width, height: r.height, legend: false };
        if !masks.iter().any(|n| inside(n, new.x, new.y) && inside(n, new.x + new.width, new.y + new.height)) {
            masks.push(new);
        }
        self.session.set_not_data_regions(&masks);
        self.session.set_size_key(key);
    }

    /// A key inside the marked legend, where none was marked yet: circles of different widths, each with a number.
    pub(crate) fn key_from_legend(&mut self) {
        let Some(r) = self.session.get_legend_region().filter(|_| self.reads_bubbles() && self.session.get_size_key().is_empty()) else { return };
        let Ok(mut key) = self.key_in(&r) else { return };
        key.retain(|k| k.value.is_some());
        if key.len() > 1 && key.windows(2).all(|k| k[1].diameter - k[0].diameter > 1.0) {
            self.session.set_size_key(&key);
        }
    }

    pub(crate) fn set_key_value(&mut self, i: usize, text: &str) {
        let v = js::string_to_number(text);
        let mut key = self.session.get_size_key().to_vec();
        let Some(k) = key.get_mut(i) else { return };
        k.value = (!js::trim(text).is_empty() && v.is_finite()).then_some(v);
        self.session.set_size_key(&key);
        self.commit();
    }

    fn drop_key_bubble(&mut self, i: usize) {
        let mut key = self.session.get_size_key().to_vec();
        key.remove(i);
        self.session.set_size_key(&key);
        self.commit();
    }
}

/// A ring round each bubble, as wide as it was measured, and round the key's.
pub fn bubble_layer(w: &Workspace, o: &mut Overlay) {
    if !w.reads_bubbles() {
        return;
    }
    let ring = |at, d: f64, stroke, dashed| Mark::Circle { at, radius: Radius::Image(d / 2.0), stroke, dashed, fill: None };
    for i in w.session.get_dataset_infos() {
        let Some(d) = w.session.all_series().get(i.index) else { continue };
        for (k, p) in d.all_points().iter().enumerate() {
            if let Some(wide) = w.session.bubble_diameter(i.index as i64, k as i64) {
                o.push(ring((p.x, p.y), wide, Stroke::new(if i.active { 1.5 } else { 1.0 }, theme::OVERLAY_STROKE), false));
            }
        }
    }
    if w.mode == ToolMode::Legend {
        for k in w.session.get_size_key() {
            o.push(ring((k.x, k.y), k.diameter, Stroke::new(2.0, theme::PRIMARY), true));
            let text = k.value.map_or("?".into(), js::number_to_string);
            o.push(Mark::Text(TextMark { at: (k.x, k.y - k.diameter / 2.0), offset: vec2(0.0, -3.0), align: Align2::CENTER_BOTTOM, text, color: theme::PRIMARY, bold: true }));
        }
    }
}

impl PlotTracerApp {
    /// The key's circles, on the Legend card.
    pub(crate) fn size_key_part(&mut self, ui: &mut Ui) {
        if self.w.extraction.run.as_ref().is_some_and(|r| matches!(r.kind, RunKind::ReadSizeKey(_))) {
            ui.label(RichText::new("Reading the key\u{2026}").size(theme::SMALL).color(theme::TEXT_LEGEND));
            return;
        }
        let key = self.w.session.get_size_key().to_vec();
        let mut gone = None;
        for (i, k) in key.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let wide = js::number_to_string((k.diameter * 10.0).round() / 10.0);
                ui.add_sized(vec2(62.0, 18.0), egui::Label::new(RichText::new(format!("\u{2300} {wide} px")).size(theme::SMALL)));
                ui.label(RichText::new("=").size(theme::SMALL));
                let stored = k.value.map(js::number_to_string).unwrap_or_default();
                let f = field(ui, Id::unique(("size-key", i)), &stored, 60.0, |t| t.hint_text("size").font(theme::font(theme::SMALL)));
                name(ui, &f.response, &format!("Size of key circle {}", i + 1));
                if let Some(t) = f.done.filter(|t| *t != stored) {
                    self.w.set_key_value(i, &t);
                }
                let x = ui.add(egui::Button::new(RichText::new("\u{2715}").size(theme::SMALL).color(theme::TEXT_LEGEND)).frame(false)).on_hover_text("Take this circle out of the key");
                name(ui, &x, &format!("Remove key circle {}", i + 1));
                if x.clicked() {
                    gone = Some(i);
                }
            });
        }
        if let Some(i) = gone {
            self.w.drop_key_bubble(i);
        }
    }
}
