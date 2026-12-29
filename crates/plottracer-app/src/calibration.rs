//! What the calibration card holds and does beside the session (`Workspace.tsx`'s calibration handlers): the data
//! area as the walk's first step, a placed value edited where it is shown, the card's stages, and the Categories
//! stage. Nothing here draws.

use crate::raster::Raster;
use crate::workspace::Workspace;
use plottracer_core::algorithms::find_lines::geom::js as v8;
use plottracer_core::algorithms::find_lines::line_key::{key_position, key_position_of_colour, key_resolution, key_value_at, line_ink_colour, read_line_key, KeyTick};
use plottracer_core::algorithms::sample_pixel::PixelSource;
use plottracer_core::model::banded_axis::TickConvention;
use plottracer_core::model::math_functions::js;
use plottracer_engine::axes_type_configs::{common_origin_reuse, option_bool, AxesOptionKind};
use plottracer_engine::calibration_card_model::{auto_axes_applies, calibration_card_model, CalibrationCardInput, CalibrationCardModel, SecondStage};
use plottracer_engine::category_tick_overlay::category_tick_detection_message;
use plottracer_engine::contour_level::ContourLevelSource;
use plottracer_engine::data_area::DataArea;
use plottracer_engine::image_edit::{with_masks_blanked, CropRect};
use plottracer_engine::ocr_words_to_ticks::TickReading;
use plottracer_engine::tool_mode::ToolMode;
use std::sync::Arc;

pub const DATA_AREA_TIP: &str = "Mark the data area: drag a box from one corner of the plot to the opposite corner. The automatic tools search inside it.";

/// A line under a control: what it found, or why it could not (then with the warning triangle).
#[derive(Debug, Clone, PartialEq)]
pub struct Notice {
    pub text: String,
    pub failed: bool,
}

/// A placed calibration value open for editing.
#[derive(Debug, Clone, PartialEq)]
pub struct EditingValue {
    pub key: String,
    pub index: usize,
    pub text: String,
}

/// Which labels the next dragged box holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelTarget {
    Category,
    Columns,
    Rows,
}

/// Names read off a row of labels, before anyone has agreed to them.
#[derive(Debug, Clone, PartialEq)]
pub struct NamesRead {
    pub target: LabelTarget,
    /// The box they were read in, to read it again at another angle.
    pub band: CropRect,
    pub names: Vec<TickReading>,
    /// The angle they were read at, and the one measured, in degrees.
    pub degrees: f64,
    pub measured: f64,
    /// Where the angle slider stands.
    pub slider: f64,
    /// Why the last reading at another angle gave nothing: these names still stand.
    pub notice: Option<String>,
}

/// The calibration card's own state, none of it the document's.
#[derive(Default)]
pub struct Calibration {
    /// The Data area chip was pressed: the next drag marks it again.
    pub data_area_chosen: bool,
    pub editing: Option<EditingValue>,
    /// What the last look for the figure's own ticks found.
    pub tick_notice: Option<Notice>,
    /// The names automatic axis detection read, offered until used or withdrawn.
    pub name_offer: Option<NamesRead>,
    /// On a graph of numbers both ways, names were found along the bottom and numbers up the side.
    pub names_along_the_bottom: bool,
    /// The names being checked before they are written.
    pub checking: Option<NamesRead>,
    /// The box to drag round printed labels, armed.
    pub reading: Option<LabelTarget>,
    /// A box just dragged round printed labels, to be read.
    pub label_box: Option<(LabelTarget, CropRect)>,
    /// The row of category labels detection found, whose names are read after Calibrate.
    pub label_row: Option<CropRect>,
    /// Calibrate was pressed and there is such a row: read it now.
    pub read_label_row: bool,
    /// Why the last automatic reading could not be done, said in the tips bar.
    pub refusal: Option<String>,
    /// A global field's typing, one undo step when it ends.
    pub global_edited: bool,
    seen: Seen,
}

/// What the last frame saw, to notice a change however it was made.
#[derive(Default, PartialEq, Clone)]
struct Seen {
    mode: Option<ToolMode>,
    calibrated: bool,
    figure: u64,
    config: String,
    refusal: Option<String>,
    masks: Vec<[u64; 4]>,
}

impl Workspace {
    /// The picture as every reader takes it: masked areas blanked.
    pub fn reading_image(&self) -> Option<Arc<Raster>> {
        let img = self.image.clone()?;
        let regions = self.session.get_not_data_regions();
        if regions.is_empty() {
            return Some(img);
        }
        let rects: Vec<CropRect> = regions.iter().map(|r| CropRect { x: r.x, y: r.y, width: r.width, height: r.height }).collect();
        Some(Arc::new(Raster { rgba: with_masks_blanked(&img.rgba, img.width, img.height, &rects), width: img.width, height: img.height }))
    }

    /// Everything the card held about the figure that has gone.
    pub fn forget_card(&mut self) {
        let seen = std::mem::take(&mut self.calib.seen);
        self.calib = Calibration { seen, ..Calibration::default() };
    }

    /// An undo changed the document under the card: what it found and what was being typed are about the old one.
    pub fn restore_card(&mut self) {
        self.calib.tick_notice = None;
        self.calib.editing = None;
        self.restore_heatmap();
    }

    /// Calibrate has read the axes: what can be read from them now is.
    pub fn after_calibrate(&mut self) {
        self.read_levels_from_key();
        self.read_missing_colors();
        // one press of Calibrate is one step, the grid it finds included
        if self.is_heatmap() {
            self.find_grid();
        }
        self.commit();
        self.calib.read_label_row = self.calib.label_row.is_some() && self.session.get_category_axis().get_axis_edges().is_some();
    }

    /// Follow what was changed elsewhere, once a frame: leaving Calibrate puts a picked Data area chip down, a
    /// calibration that was lost opens the card on the Calibrate it now needs, and a refusal goes with its gesture.
    pub fn follow_calibration(&mut self) {
        let now = Seen {
            mode: Some(self.mode),
            calibrated: self.session.is_calibrated(),
            figure: self.image_revision,
            config: self.config_id.clone(),
            refusal: self.calib.refusal.clone(),
            masks: self.session.get_not_data_regions().iter().map(|r| [r.x, r.y, r.width, r.height].map(f64::to_bits)).collect(),
        };
        let was = std::mem::replace(&mut self.calib.seen, now.clone());
        if self.is_heatmap() && was.masks != now.masks {
            self.reread_cells();
        }
        self.canvas.offered_names = self.offered_tick_names();
        if self.mode != ToolMode::Calibrate {
            self.calib.data_area_chosen = false;
        }
        if was.config != now.config || was.figure != now.figure {
            self.calib.data_area_chosen = false;
        }
        if was.calibrated && !now.calibrated && self.figure_captured && self.session.get_current_step().is_none() {
            self.open_card(true);
            self.calib.seen.mode = Some(self.mode);
        }
        let moved = was.mode != now.mode || was.figure != now.figure || was.config != now.config;
        // one raised in the gesture that moved it is about that gesture, and stays
        if moved && was.refusal == now.refusal {
            self.calib.refusal = None;
            self.calib.seen.refusal = None;
        }
    }

    /// Open or fold the card. Opening it makes Calibrate the tool: the two are one.
    pub fn open_card(&mut self, open: bool) {
        self.calib_expanded = open;
        if open {
            self.mode = ToolMode::Calibrate;
        }
    }

    // ---------------------------------------------------------------- what the card shows

    fn second_stage(&self) -> Option<SecondStage> {
        self.session.get_config().second_stage.as_ref().map(|s| SecondStage {
            label: s.label.to_string(),
            ending: s.ending.to_string(),
            done: s.done.map(str::to_string),
            precondition: s.precondition.map(str::to_string),
        })
    }

    /// Is naming the categories offered? Not in the Trace Challenge: there only the values are read.
    pub fn shows_category_stage(&self) -> bool {
        self.session.supports_category_ticks() && self.challenge.phase.is_none()
    }

    pub fn second_stage_complete(&self) -> bool {
        if self.is_heatmap() {
            !self.heatmap.cells.is_empty()
        } else {
            self.session.supports_category_ticks() && self.session.get_category_axis().categories_marked()
        }
    }

    pub fn card_model(&self) -> CalibrationCardModel {
        calibration_card_model(&CalibrationCardInput {
            second_stage: self.second_stage(),
            figure_captured: self.figure_captured,
            calibrated: self.session.is_calibrated(),
            placed: self.session.get_placed_points().0.len() as f64,
            steps: self.session.get_steps().len() as f64,
            second_stage_complete: self.second_stage_complete(),
            second_stage_summary: self.is_heatmap().then(|| format!("{} cells read", self.heatmap.cells.len())),
            expanded: self.calib_expanded,
        })
    }

    pub fn keeps_card_open(&self) -> bool {
        plottracer_engine::calibration_card_model::keeps_card_open_after_calibrate(self.second_stage().as_ref(), self.second_stage_complete())
    }

    /// Can automatic axis detection fill this type's walk?
    pub fn auto_axes_apply(&self) -> bool {
        let c = self.session.get_config();
        // the steps of a break stand beside the axis's own, and are placed too where the numbers show one
        let keys: Vec<String> = self.session.get_steps().into_iter().map(|s| s.key).filter(|k| !k.ends_with("break") && !k.contains("past")).collect();
        auto_axes_applies(c.axes_kind.as_str(), c.category_ticks.is_some(), &keys)
    }

    /// The step whose placed pixel the pending one was taken from, by its label.
    pub fn pixel_reused_from(&self) -> Option<String> {
        self.session.get_pending_pixel()?;
        let step = self.session.get_current_step()?;
        let placed = self.session.get_placed_points();
        let (from, _) = common_origin_reuse(self.session.get_config(), self.shares_corner(), Some(&step.key), &|k| placed.has(k), Some(&step))?;
        Some(self.session.get_steps().into_iter().find(|s| s.key == from).map_or(from, |s| s.label))
    }

    /// Is a box round printed labels what the next drag draws?
    pub fn reading_labels(&self) -> Option<LabelTarget> {
        self.calib.reading.filter(|_| self.mode == ToolMode::Calibrate && self.calib_expanded)
    }

    /// Ask for a box round these labels, or put the question down again.
    pub fn arm_labels(&mut self, target: LabelTarget) {
        self.calib.refusal = None;
        self.calib.reading = if self.reading_labels() == Some(target) { None } else { Some(target) };
        self.mode = ToolMode::Calibrate;
    }

    // ---------------------------------------------------------------- the data area

    /// Is the data area what the walk asks for now?
    pub fn data_area_step(&self) -> bool {
        self.mode == ToolMode::Calibrate
            && self.figure_captured
            && self.calib_expanded
            && self.eyedropper.is_none()
            && (self.calib.data_area_chosen
                || (self.session.get_data_area().is_none() && self.session.get_placed_points().0.is_empty() && !self.session.is_step_chosen()))
    }

    pub fn choose_data_area(&mut self) {
        self.calib.data_area_chosen = true;
        self.mode = ToolMode::Calibrate;
    }

    pub fn mark_data_area(&mut self, x: f64, y: f64, width: f64, height: f64) {
        if self.session.set_data_area(DataArea { x, y, width, height }) {
            self.calib.data_area_chosen = false;
            self.commit();
        }
    }

    // ---------------------------------------------------------------- the walk

    pub fn begin_value_edit(&mut self, key: &str, index: usize, text: &str) {
        self.calib.editing = Some(EditingValue { key: key.into(), index, text: text.into() });
    }

    /// Write the edited value into the placed point: everything read through the calibration is read again.
    pub fn commit_value_edit(&mut self) {
        let Some(e) = self.calib.editing.take() else { return };
        let Some(p) = self.session.get_placed_points().get(&e.key) else { return };
        let mut values = p.values.clone();
        let Some(v) = values.get_mut(e.index) else { return };
        *v = e.text;
        if self.session.set_calibration_values(&e.key, &values) {
            self.commit();
        }
    }

    /// An option of the graph type. What is typed for a question that no longer exists goes with it, and an option
    /// governed by one just turned off goes back to its default, so no greyed control holds a hidden answer.
    pub fn set_axes_option(&mut self, key: &str, value: &str) {
        let asks = |w: &Workspace| w.session.get_current_step().map(|s| s.value_fields.iter().map(|f| f.label.clone()).collect::<Vec<_>>());
        let before = asks(self);
        self.session.set_option(key, value);
        if value == "false" {
            let governed: Vec<(&'static str, String)> = self
                .session
                .get_config()
                .options
                .iter()
                .flatten()
                .filter(|o| o.active_when == Some(key))
                .map(|o| {
                    let default = match &o.kind {
                        AxesOptionKind::Checkbox { default } => default.to_string(),
                        AxesOptionKind::Choice { default, .. } | AxesOptionKind::Text { default, .. } => default.to_string(),
                    };
                    (o.key, default)
                })
                .collect();
            for (k, default) in governed {
                self.session.set_option(k, &default);
            }
        }
        if asks(self) != before {
            self.prefill_values();
        }
        self.commit();
    }

    pub fn set_global_field(&mut self, key: &str, text: &str) {
        self.session.set_global_field_value(key, text);
        self.calib.global_edited = true;
    }

    /// Typing in a global field is one undo step, when it ends.
    pub fn end_global_edit(&mut self) {
        if std::mem::take(&mut self.calib.global_edited) {
            self.commit();
        }
    }

    // ---------------------------------------------------------------- the Categories stage

    /// Accept the ticks as the figure's category boundaries: the card's second stage is done.
    pub fn mark_categories(&mut self) {
        if self.session.mark_categories() {
            self.commit();
        }
        self.calib_expanded = false;
        self.mode = ToolMode::Pan;
    }

    pub fn set_tick_convention(&mut self, c: TickConvention) {
        if self.session.set_category_tick_convention(c) {
            self.commit();
        }
    }

    pub fn detect_ticks(&mut self) {
        let Some(img) = self.reading_image() else { return };
        let found = self.session.detect_category_ticks(&PixelSource { data: &img.rgba, width: img.width, height: img.height });
        let Some(found) = found else {
            self.calib.tick_notice = None;
            return;
        };
        let applied = found.fits && self.session.apply_detected_category_ticks(&found.positions);
        self.calib.tick_notice =
            Some(Notice { text: category_tick_detection_message(found.positions.len() as f64, found.expected as f64, applied), failed: !applied });
        if applied {
            self.commit();
        }
    }

    /// Write names onto the axis they were read for. Blank ones are left out: nothing is unnamed by a reading.
    pub fn use_names(&mut self, read: &NamesRead) {
        let named: Vec<(usize, String)> = read.names.iter().map(|n| (n.category_index, js::trim(&n.text).to_string())).filter(|(_, t)| !t.is_empty()).collect();
        let mut wrote = false;
        match read.target {
            LabelTarget::Category => {
                for (i, name) in &named {
                    wrote |= self.session.rename_category(*i as f64, name);
                }
            }
            LabelTarget::Columns | LabelTarget::Rows if self.reads_bubbles() => {
                wrote = self.name_axis(read.target == LabelTarget::Columns, &named);
            }
            LabelTarget::Columns | LabelTarget::Rows => {
                wrote = !named.is_empty();
                self.name_bands(read.target == LabelTarget::Columns, &named);
            }
        }
        self.calib.checking = None;
        self.calib.refusal = None;
        self.calib.reading = None;
        self.calib.name_offer = None;
        self.calib.label_row = None;
        if wrote {
            self.commit();
        }
    }

    /// The offered names, one per tick, to stand in grey under the ticks they would name; only while tick and
    /// category are the same thing.
    pub fn offered_tick_names(&self) -> Option<Vec<Option<String>>> {
        let offer = self.calib.name_offer.as_ref().filter(|_| self.session.is_calibrated())?;
        let ca = self.session.get_category_axis();
        let n = ca.get_tick_points().len();
        if ca.get_convention() != TickConvention::Centered || n != ca.get_category_count() {
            return None;
        }
        Some((0..n).map(|i| offer.names.iter().find(|p| p.category_index == i).map(|p| js::trim(&p.text).to_string()).filter(|t| !t.is_empty())).collect())
    }

    // ---------------------------------------------------------------- contour levels from the color key

    /// Give every line the level its color has on the key, except one the user typed or a label gave. Returns how
    /// many were set and how many lines are not on the key, or None when there is no calibrated key to read.
    pub fn read_levels_from_key(&mut self) -> Option<(usize, usize)> {
        let options = self.session.get_options().clone();
        if self.config_id != "contour" || !option_bool(&options, "hasColourKey") {
            return None;
        }
        let img = self.image.clone()?;
        let at = |k: &str| self.session.get_placed_points().get(k).map(|p| ([p.px, p.py], p.values.first().map_or(f64::NAN, |v| js::string_to_number(v))));
        let (k1, k2, kv1, kv2) = (at("k1")?, at("k2")?, at("kv1")?, at("kv2")?);
        let key = read_line_key(&img.rgba, img.width, img.height, k1.0, k2.0)?;
        let tick = |p: ([f64; 2], f64)| KeyTick { t: key_position(&key, p.0), value: p.1 };
        let (a, b) = (tick(kv1), tick(kv2));
        let log = option_bool(&options, "isLogLevel");
        let length = v8::hypot(&[key.to[0] - key.from[0], key.to[1] - key.from[1]]);
        let (mut set, mut off_key) = (0, 0);
        for i in 0..self.session.series_count() {
            let i = i as i64;
            let current = self.session.get_contour_level(i);
            if current.as_ref().is_some_and(|c| !matches!(c.source, ContourLevelSource::Key | ContourLevelSource::Interpolated)) {
                continue;
            }
            let Some(points) = self.session.get_line_points(i).filter(|p| p.len() >= 2) else { continue };
            let points: Vec<[f64; 2]> = points.iter().map(|p| [p.x, p.y]).collect();
            let place = line_ink_colour(&img.rgba, img.width, img.height, &points).and_then(|ink| key_position_of_colour(&key, ink, 30.0));
            let value = place.and_then(|t| key_value_at(t, a, b, log)).filter(|v| v.is_finite());
            let (Some(t), Some(v)) = (place, value) else {
                off_key += 1;
                if current.is_some_and(|c| c.source == ContourLevelSource::Key) {
                    self.session.set_contour_level(i, None, ContourLevelSource::Key);
                }
                continue;
            };
            let step = key_resolution(length, a, b, log, t);
            let decimals = if step > 0.0 { (-step.log10().floor()).clamp(0.0, 12.0) as usize } else { 6 };
            self.session.set_contour_level(i, Some(js::string_to_number(&v8::to_fixed(v, decimals))), ContourLevelSource::Key);
            set += 1;
        }
        Some((set, off_key))
    }
}
