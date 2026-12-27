//! The bubbles of a bubble chart: found on the picture, placed by a click or a drag, ringed on the figure, and their size
//! key on the Legend card. Cases: docs/v3.3-bubble-cases.md.

use crate::app::PlotTracerApp;
use crate::calibration::LabelTarget;
use crate::calibration_card::{plain, secondary, stage_row};
use crate::extraction::RunKind;
use crate::overlays::{BoxDrag, Mark, Overlay, Radius, TextMark};
use crate::raster::Raster;
use crate::series_panel::field;
use crate::theme;
use crate::widgets::name;
use crate::workspace::Workspace;
use egui::{vec2, Align2, Id, RichText, Stroke, Ui};
use plottracer_core::algorithms::circles::{fill, find_circles, line_color, Circle};
use plottracer_core::algorithms::find_lines::ink::Rgb;
use plottracer_core::algorithms::line_style::paper_colour;
use plottracer_core::algorithms::sample_pixel::PixelSource;
use plottracer_core::model::math_functions::js;
use plottracer_core::model::plot_data_format::{KeyBubble, NotDataRegion};
use plottracer_engine::auto_extract::{SAME_FILL, SAME_INK};
use plottracer_engine::axes_type_configs::option_bool;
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

/// The color of a bubble there; one with nothing in it has the color of its line.
fn color_at(img: &Raster, x: f64, y: f64, r: f64) -> Rgb {
    let source = PixelSource { data: &img.rgba, width: img.width, height: img.height };
    let color = fill(&source, x, y, r);
    if far(&color, &paper_colour(&img.rgba, img.width, img.height)) < SAME_INK / 2.0 { line_color(&source, &Circle { x, y, r, color, seen: 1.0 }) } else { color }
}

/// Every circle with its middle in the box. One with nothing in it has the color of its line.
fn circles_in(img: &Raster, area: (f64, f64, f64, f64)) -> Vec<Circle> {
    circles_up_to(img, area, area.2.min(area.3) / 2.0)
}

/// The same for those of at most this radius.
fn circles_up_to(img: &Raster, area: (f64, f64, f64, f64), most: f64) -> Vec<Circle> {
    let source = PixelSource { data: &img.rgba, width: img.width, height: img.height };
    let paper = paper_colour(&img.rgba, img.width, img.height);
    let mut found = find_circles(&source, area, (NARROWEST / 2.0, most));
    for c in &mut found {
        if far(&c.color, &paper) < SAME_INK / 2.0 {
            c.color = line_color(&source, c);
        }
    }
    found
}

/// The colors of the bubbles, each once, that of most bubbles first. Two shades near each other are two where several
/// bubbles have each of them; a bubble that others shine through has a shade of its own, and is of the nearest.
pub(crate) fn bubble_colors(found: &[Circle]) -> Vec<Rgb> {
    let mut seen: Vec<(Rgb, usize)> = Vec::new();
    for c in found {
        let near = seen.iter_mut().filter(|s| far(&s.0, &c.color) <= SAME_FILL).min_by(|a, b| far(&a.0, &c.color).total_cmp(&far(&b.0, &c.color)));
        match near {
            Some(s) => s.1 += 1,
            None => seen.push((c.color, 1)),
        }
    }
    seen.sort_by_key(|s| std::cmp::Reverse(s.1));
    let several = (found.len() / 10).max(3);
    let mut out: Vec<(Rgb, usize)> = Vec::new();
    for s in seen {
        match out.iter_mut().find(|o| far(&o.0, &s.0) <= SAME_INK).filter(|_| s.1 < several) {
            Some(o) => o.1 += s.1,
            None => out.push(s),
        }
    }
    out.sort_by_key(|s| std::cmp::Reverse(s.1));
    out.into_iter().map(|s| s.0).collect()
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

    /// An axis has names, as calibrated or as it is being calibrated.
    pub(crate) fn has_names_axis(&self) -> bool {
        let o = self.session.get_options();
        self.reads_bubbles() && (option_bool(o, "xIsCategory") || option_bool(o, "yIsCategory"))
    }

    /// The places halfway between the names of an axis, at the figure's edge, and whether they run along X. An axis of
    /// numbers has the two ends of the data area.
    pub(crate) fn names_frame(&self, columns: bool) -> Option<(Vec<(f64, f64)>, bool)> {
        let area = self.session.get_data_area()?;
        let (axis, start, end) = if columns { (0, area.x, area.x + area.width) } else { (1, area.y, area.y + area.height) };
        let edge = |v: f64| if columns { (v, area.y + area.height) } else { (area.x, v) };
        let Some(n) = self.session.names_along(axis) else { return Some((vec![edge(start), edge(end)], columns)) };
        let at = |k: &str| self.session.get_placed_points().get(k).map(|p| if columns { p.px } else { p.py });
        let (a, b) = if columns { (at("x1")?, at("x2")?) } else { (at("y1")?, at("y2")?) };
        let step = (b - a) / (n - 1) as f64;
        Some(((0..=n).map(|i| edge(a + step * (i as f64 - 0.5))).collect(), columns))
    }

    /// Write names onto an axis. False when none of them has a place there.
    pub(crate) fn name_axis(&mut self, columns: bool, names: &[(usize, String)]) -> bool {
        names.iter().fold(false, |wrote, (i, name)| self.session.set_axis_name(usize::from(!columns), *i, name) || wrote)
    }

    /// The colors of bubbles that have none yet: those of a project from before colors were recorded.
    pub(crate) fn read_missing_colors(&mut self) {
        if !self.session.color_is_value() {
            return;
        }
        let Some(img) = self.image.clone() else { return };
        for s in 0..self.session.series_count() as i64 {
            let at: Vec<(f64, f64)> = self.session.all_series()[s as usize].all_points().iter().map(|p| (p.x, p.y)).collect();
            for (i, (x, y)) in at.into_iter().enumerate() {
                if let (None, Some(d)) = (self.session.bubble_color(s, i as i64), self.session.bubble_diameter(s, i as i64)) {
                    self.session.set_bubble_color(s, i as i64, color_at(&img, x, y, d / 2.0));
                }
            }
        }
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
        let of = self.bubbles_asked_of();
        if self.extraction.bubbles.of != of {
            let found = self.reading_image().map(|i| self.bubbles_on(&i)).unwrap_or_default();
            self.extraction.bubbles = Seen { of, found: Arc::new(found), read: false };
        }
        self.extraction.bubbles.found.clone()
    }

    /// Those that can be under a click: looked for round it alone, and wider as long as none is found. The whole of a large
    /// figure takes seconds, and the window would stand still.
    fn bubbles_near(&self, x: f64, y: f64) -> Arc<Vec<Circle>> {
        if self.extraction.bubbles.of == self.bubbles_asked_of() {
            return self.extraction.bubbles.found.clone();
        }
        let Some(img) = self.reading_image() else { return Arc::default() };
        let whole = self.search_region().map_or((0.0, 0.0, img.width as f64, img.height as f64), |r| (r.x, r.y, r.width, r.height));
        for r in [40.0, 80.0, 160.0, 320.0] {
            let (x0, y0) = ((x - 2.0 * r).max(whole.0), (y - 2.0 * r).max(whole.1));
            let (x1, y1) = ((x + 2.0 * r).min(whole.0 + whole.2), (y + 2.0 * r).min(whole.1 + whole.3));
            if x1 - x0 < NARROWEST || y1 - y0 < NARROWEST {
                break;
            }
            let found = circles_up_to(&img, (x0, y0, x1 - x0, y1 - y0), r);
            if found.iter().any(|c| (c.x - x).hypot(c.y - y) <= 1.05 * c.r) {
                return Arc::new(found);
            }
            if 2.0 * r > whole.2.max(whole.3) {
                break;
            }
        }
        Arc::default()
    }

    fn bubbles_asked_of(&self) -> Vec<u64> {
        let mut of = vec![self.image_revision];
        of.extend(self.search_region().iter().flat_map(|r| [r.x, r.y, r.width, r.height]).map(f64::to_bits));
        of.extend(self.session.get_not_data_regions().iter().flat_map(|r| [r.x, r.y, r.width, r.height]).map(f64::to_bits));
        of
    }

    /// The bubbles of a color. `others`: the colors of the other series read with it, each bubble going to the nearest.
    pub(crate) fn trace_bubbles(&mut self, img: &Raster, target: Rgb) -> Result<(String, bool), String> {
        let tolerance = self.extraction.inputs.tolerance;
        let others = std::mem::take(&mut self.extraction.other_bubbles);
        // where bubbles lie over each other their colors change: told from a few known ones, they may be further off
        let most = if others.is_empty() { tolerance } else { 2.0 * tolerance };
        // where a color is a value, all of them are one series
        let every = std::mem::take(&mut self.extraction.every_bubble);
        let mine = |c: &&Circle| {
            let off = far(&c.color, &target);
            every || off <= most && others.iter().all(|o| far(&c.color, o) >= off)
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
                self.session.add_bubble(c.x, c.y, Some(2.0 * c.r), Some(c.color));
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
        let seen = self.bubbles_near(x, y);
        let off = |c: &Circle| (c.x - x).hypot(c.y - y) / c.r;
        // of bubbles over each other, the one whose middle is nearest for its width
        let under = seen.iter().filter(|c| off(c) <= 1.05).min_by(|a, b| off(a).total_cmp(&off(b)));
        let Some(c) = under else { return self.session.add_bubble(x, y, None, None) };
        if let Some(i) = self.bubble_at(c.x, c.y, self.session.get_active_dataset_index()) {
            // recorded already: it is shown, not recorded twice
            self.active_point = Some(i);
            return DataPointClickResult::Ignored;
        }
        self.session.add_bubble(c.x, c.y, Some(2.0 * c.r), Some(c.color))
    }

    /// A drag from one side of a bubble to the other; a click is a click.
    pub(crate) fn bubble_dragged(&mut self, b: BoxDrag) {
        let (dx, dy) = ((b.to.0 - b.from.0).abs(), (b.to.1 - b.from.1).abs());
        let wide = dx.max(dy);
        if wide < 3.0 {
            return self.place_point(b.to.0, b.to.1);
        }
        let (x, y) = ((b.from.0 + b.to.0) / 2.0, (b.from.1 + b.to.1) / 2.0);
        let color = self.image.as_ref().map(|i| color_at(i, x, y, wide / 2.0));
        if self.session.add_bubble(x, y, Some(wide), color) == DataPointClickResult::PointAdded {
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

    /// A key inside the marked legend, where none was marked yet: circles of different widths, each with a number. What was
    /// read, or what is missing, in a sentence.
    pub(crate) fn key_from_legend(&mut self) -> Option<String> {
        let r = self.session.get_legend_region().filter(|_| self.reads_bubbles() && self.session.get_size_key().is_empty())?;
        let img = self.image.clone()?;
        let (key, rest): (Vec<_>, Vec<_>) = self.key_in(&r).ok()?.into_iter().partition(|k| k.value.is_some());
        if key.len() < 2 || !key.windows(2).all(|k| k[1].diameter - k[0].diameter > 1.0) {
            return None;
        }
        let color = |k: &KeyBubble| color_at(&img, k.x, k.y, k.diameter / 2.0);
        // the circles of the series stand in the same column, in colors of their own
        if rest.iter().any(|k| far(&color(k), &color(&key[0])) <= SAME_INK) {
            return Some("The legend has a size key, and the number of one of its circles could not be read: mark it on the Legend card.".into());
        }
        self.session.set_size_key(&key);
        let sizes: Vec<String> = key.iter().filter_map(|k| Some(js::number_to_string(k.value?))).collect();
        Some(format!("Size key read from the legend: {}. Check it on the Legend card.", sizes.join(", ")))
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
    /// The names of a calibrated axis of names, on the Calibration card.
    pub(crate) fn axis_names_row(&mut self, ui: &mut Ui) {
        let armed = self.w.reading_labels();
        stage_row(ui, "Names", |ui| {
            for (axis, target, rest, drag) in [
                (0, LabelTarget::Columns, "Read column names", "Drag a box round the column labels..."),
                (1, LabelTarget::Rows, "Read row names", "Drag a box round the row labels..."),
            ] {
                let Some(n) = self.w.session.names_along(axis) else { continue };
                if plain(ui, if armed == Some(target) { drag } else { rest }).on_hover_text("Read the names printed along this axis from a box you drag round them").clicked() {
                    self.w.arm_labels(target);
                }
                let known = (0..n).filter(|&i| !self.w.session.axis_name(axis, i).is_empty()).count();
                ui.label(secondary(format!("{known} of {n} named")));
            }
        });
        ui.label(secondary("Or double-click a name in the table to type it."));
    }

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
