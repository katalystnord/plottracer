//! The Error bars card (`ErrorBarsCard.tsx`): error is a property of a series, so it is added to a traced one. The card
//! asks for the series and for the name the caption gives; a drag from a point to its cap, or Find error bars, records.

use crate::app::PlotTracerApp;
use crate::card::{self, small, CardLook};
use crate::overlays::{Gesture, GestureKind, Px};
use crate::places::{append_places, LinePlace, ListedBy, PlaceSort};
use crate::rail::RailTool;
use crate::theme;
use crate::widgets::{name, warning_line, wide_button};
use crate::workspace::Workspace;
use egui::{text::LayoutJob, vec2, Button, Label, Popup, RichText, Sense, TextEdit, TextFormat, Ui};
use plottracer_core::algorithms::error_bar_find::{AbsentWhy, RasterImage};
use plottracer_core::model::math_functions::js;
use plottracer_engine::calibration_session::{AbsentEnd, SeriesErrorFind};
use plottracer_engine::error_relation::resolve_error_target;
use plottracer_engine::tool_mode::ToolMode;

/// The words a caption usually uses, offered and never picked: the kind is printed in the caption, and only the user
/// can read it.
const KINDS: [&str; 5] = ["SD", "SEM", "95% CI", "range", "IQR"];

/// How near a point a drag to its cap may start, in image pixels.
const SNAP: f64 = 14.0;

pub struct ErrorBars {
    /// The series error is added to, by name: an index would move when a series is removed.
    pub target: Option<String>,
    pub base_name: String,
    /// Why the last drag was refused.
    pub notice: Option<String>,
    /// What Find error bars did, a line per series; true is a warning.
    pub found: Option<Vec<(String, bool)>>,
    pub open: bool,
}

impl Default for ErrorBars {
    fn default() -> Self {
        ErrorBars { target: None, base_name: String::new(), notice: None, found: None, open: true }
    }
}

/// The drag that links a point to its cap. It starts only on a point of the series error is added to.
pub fn link_gesture(w: &Workspace) -> Option<Gesture> {
    (w.mode == ToolMode::ErrorBars).then(|| {
        Gesture::new(GestureKind::Link {
            snap: |w, x, y| w.session.nearest_datum_pixel(w.error_target() as i64, (x, y), SNAP).map(|(_, p)| (p.x, p.y)),
            done: Workspace::link_cap,
        })
    })
}

impl ErrorBars {
    /// Another figure: only the name typed for the kind of error stays.
    pub fn forget_figure(&mut self) {
        *self = ErrorBars { base_name: std::mem::take(&mut self.base_name), ..Default::default() };
    }
}

const NONE_AT_ALL: &str = "No error bars found on this figure. If it has some, drag from a data point out to its error cap.";

/// The sides on which not one point of the series has an end, when the other side has some: a figure that draws only
/// the upper half, or bars that hide the lower one. With an end across as well it cannot be told from the counts, and
/// nothing is said.
fn nowhere(sr: &SeriesErrorFind) -> Vec<&'static str> {
    let without = |side: &str| sr.absent.iter().filter(|x| x.side == side && x.why == AbsentWhy::NoStem).count();
    let missing = |side: &str| sr.absent.iter().filter(|x| x.side == side).count();
    let ends = sr.found + sr.kept;
    // the ends found are those of the points without this side's end, less the other side's own gaps
    [("upper", "lower"), ("lower", "upper")]
        .into_iter()
        .filter(|(side, other)| ends > 0 && without(side) == missing(side) && missing(side).checked_sub(missing(other)) == Some(ends))
        .map(|(side, _)| side)
        .collect()
}

impl Workspace {
    /// The series a cap goes to: the one picked, or the active one.
    pub fn error_target(&self) -> usize {
        let infos: Vec<(i64, String)> = self.session.get_dataset_infos().into_iter().map(|d| (d.index as i64, d.name)).collect();
        let active = self.session.get_active_dataset_index();
        usize::try_from(resolve_error_target(&infos, self.error_bars.target.as_deref(), active as i64)).unwrap_or(active)
    }

    pub fn link_cap(&mut self, from: Px, to: Px) {
        let name = self.error_bars.base_name.clone();
        let target = self.error_target() as i64;
        let refused = self.session.capture_error_cap(target, from, to, &name);
        self.error_bars.found = None;
        if refused.is_none() {
            self.commit();
        }
        self.error_bars.notice = refused;
    }

    /// Measure every point's bar ends off the figure, on every series at once.
    pub fn find_error_bars(&mut self) {
        let Some(img) = self.image.clone() else { return };
        let name = self.error_bars.base_name.clone();
        let r = self.session.find_error_bars_every_series(&name, &RasterImage { data: &img.rgba, width: img.width, height: img.height });
        if r.refusal.is_some() {
            self.error_bars.notice = r.refusal;
            return;
        }
        // what no point has is said once, in the card: only a point that differs from the others is a place to check
        let listed = |sr: &SeriesErrorFind| -> Vec<AbsentEnd> {
            let once = nowhere(sr);
            sr.absent.iter().filter(|x| x.why == AbsentWhy::RunsOn || (r.expected && !once.contains(&x.side))).cloned().collect()
        };
        let mut places = Vec::new();
        for sr in &r.series {
            for x in &listed(sr) {
                let (n, side) = (&sr.name, x.side);
                let text = match x.why {
                    AbsentWhy::RunsOn => format!("{n}: the {side} error bar here runs on into other ink, so where it ends cannot be told: drag from the point to its cap."),
                    AbsentWhy::NoStem => format!("{n}: the {side} error bar here could not be detected, though the figure has error bars: drag from the point to its cap."),
                };
                places.push(LinePlace::new(PlaceSort::ErrorBars, [x.at.0, x.at.1], text).from(ListedBy::FindErrorBars));
            }
        }
        // its own places from the press before are replaced, and Auto-extract's "press Find error bars" is done for
        // every series that now has them
        let done: Vec<&String> = r.series.iter().filter(|s| s.refusal.is_none() && s.found + s.kept > 0).map(|s| &s.name).collect();
        self.extraction.places.retain(|p| match &p.from {
            Some(ListedBy::FindErrorBars) => false,
            Some(ListedBy::ErrorBarsSeen(series)) => !done.contains(&series),
            None => true,
        });
        append_places(&mut self.extraction.places, places);
        let none_at_all = !r.expected && r.series.iter().all(|sr| sr.refusal.is_none() && listed(sr).is_empty());
        let said = r.series.iter().map(|sr| {
            if let Some(why) = &sr.refusal {
                return (format!("{}: {why}", sr.name), true);
            }
            let ends = sr.found + sr.kept;
            let mut parts = Vec::new();
            if ends == 0 {
                parts.push("no error bar ends found".to_string());
            } else {
                parts.push(format!("{} error bar end{} found", sr.found, if sr.found == 1 { "" } else { "s" }));
            }
            if sr.kept > 0 {
                parts.push(format!("{} already placed and left as they were", sr.kept));
            }
            if ends > 0 {
                parts.extend(nowhere(sr).iter().map(|side| format!("no {side} ones on any point")));
            }
            let listed = listed(sr).len();
            if listed > 0 {
                parts.push(format!("{listed} could not be detected, listed in Places to check"));
            }
            (format!("{}: {}.", sr.name, parts.join("; ")), listed > 0)
        });
        let said = if none_at_all { vec![(NONE_AT_ALL.to_string(), false)] } else { said.collect() };
        self.error_bars.found = Some(said);
        self.error_bars.notice = None;
        if r.series.iter().any(|s| s.found > 0) {
            self.commit();
        }
    }
}

/// A small grey sentence whose `**words**` are bold.
fn hint(ui: &mut Ui, text: &str) {
    let mut job = LayoutJob::default();
    for (k, part) in text.split("**").enumerate() {
        let font = if k % 2 == 1 { theme::bold(theme::SMALL) } else { theme::font(theme::SMALL) };
        job.append(part, 0.0, TextFormat::simple(font, theme::TEXT_LEGEND));
    }
    ui.add(Label::new(job).wrap());
}

impl PlotTracerApp {
    pub(crate) fn error_bars_card(&mut self, ctx: &egui::Context) {
        let Some(at) = self.rail_state.anchor(RailTool::ErrorBars) else { return };
        card::show(ctx, "error-bars", at, CardLook { width: 232.0, ..Default::default() }, |ui| {
            let mut open = self.w.error_bars.open;
            card::folding_title(ui, &mut self.icons, "Error bars", &mut open);
            self.w.error_bars.open = open;
            if open {
                self.error_bars_content(ui);
            }
        });
    }

    fn error_bars_content(&mut self, ui: &mut Ui) {
        let infos = self.w.session.get_dataset_infos();
        let target = self.w.error_target();
        let calibrated = self.w.session.get_axes().is_some();
        let greyed = if !calibrated {
            Some("Calibrate the chart first.")
        } else if infos.iter().all(|d| d.point_count == 0) {
            Some("Place at least one point first - an error bar hangs off a data point.")
        } else {
            None
        };
        let size = vec2(ui.available_width(), 22.0);
        let find = wide_button(ui, greyed.is_none(), size, Button::new(RichText::new("Find error bars").size(12.0)));
        let find = match greyed {
            Some(why) => find.on_disabled_hover_text(why),
            None => find,
        };
        if find.clicked() {
            self.w.find_error_bars();
        }
        for (text, warns) in self.w.error_bars.found.clone().unwrap_or_default() {
            if warns {
                warning_line(ui, &mut self.icons, &text);
            } else {
                hint(ui, &text);
            }
        }

        let label = |ui: &mut Ui, t: &str| {
            ui.label(small(t).color(theme::TEXT_LEGEND));
        };
        let of = infos.get(target).map_or("", |d| d.name.as_str());
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            label(ui, "Error for");
            let c = crate::widgets::on_white(ui, theme::BORDER, |ui| egui::ComboBox::from_id_salt("error-target").width(ui.available_width()).selected_text(RichText::new(of).size(theme::SMALL)).icon(crate::widgets::chevron).show_ui(ui, |ui| {
                for d in &infos {
                    if ui.selectable_label(d.index == target, &d.name).clicked() {
                        self.w.error_bars.target = Some(d.name.clone());
                        self.w.error_bars.notice = None;
                        self.w.error_bars.found = None;
                    }
                }
            }));
            name(ui, &c.response, "Error for");
        });
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            label(ui, "Name");
            self.error_name_field(ui);
        });
        let base = js::trim(&self.w.error_bars.base_name).to_string();
        if base.is_empty() {
            hint(ui, "Name the error as the figure\u{2019}s caption does - its columns take that name.");
        } else {
            hint(ui, &format!("Records into **{base} upper** and **{base} lower**."));
        }
        card::divider(ui);

        if !calibrated {
            hint(ui, "Calibrate the chart first.");
        } else if infos.get(target).is_none_or(|d| d.point_count == 0) {
            hint(ui, &format!("Place at least one point on **{of}** first - an error bar hangs off a data point."));
        } else {
            let mut t = "Drag from a data point out to its error cap. A cap is placed on each side - the lower one mirrored as a starting position. Drag either cap to where the figure draws it.".to_string();
            let ends = self.w.session.get_error_carrier_names(None);
            if let [first, .., last] = ends.as_slice() {
                t += &format!(" **Each end carries its own error**: drag from the {first} end and from the {last} end separately, and each gets its own columns.");
            }
            hint(ui, &t);
        }
        if let Some(n) = self.w.error_bars.notice.clone() {
            warning_line(ui, &mut self.icons, &n);
        }

        let recorded: Vec<_> = infos.iter().filter(|d| self.w.session.get_error_relation(d.index as i64).is_some()).collect();
        if recorded.is_empty() {
            return;
        }
        card::divider(ui);
        ui.label(RichText::new("Recorded").font(theme::bold(theme::SMALL)).color(theme::TEXT_LEGEND));
        for d in recorded {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (rect, _) = ui.allocate_exact_size(vec2(9.0, 9.0), Sense::hover());
                ui.painter().rect_filled(rect, 2.0, theme::rgb(d.color));
                let row = ui.add(Label::new(RichText::new(&d.name).size(theme::SMALL)).truncate().sense(Sense::click()));
                if row.on_hover_text("Select this series to drag its caps").clicked() {
                    self.w.select_series(d.index);
                }
                label(ui, &d.point_count.to_string());
            });
        }
    }

    /// Free text, with the caption's usual words offered under it while it is empty or being typed.
    fn error_name_field(&mut self, ui: &mut Ui) {
        let e = &mut self.w.error_bars;
        let r = crate::widgets::on_white(ui, theme::BORDER, |ui| ui.add(TextEdit::singleline(&mut e.base_name).hint_text(RichText::new("from the caption\u{2026}").size(theme::SMALL)).desired_width(f32::INFINITY).font(theme::font(theme::SMALL))));
        name(ui, &r, "Name");
        let mut changed = r.changed();
        let typed = e.base_name.to_lowercase();
        let offers: Vec<&str> = KINDS.into_iter().filter(|k| k.to_lowercase().contains(&typed) && *k != e.base_name).collect();
        let id = r.id.with("kinds");
        let over_list = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
        let open = !offers.is_empty() && (r.has_focus() || over_list);
        let list = Popup::from_response(&r).id(id).open(open).width(r.rect.width()).show(|ui| {
            for k in &offers {
                if ui.selectable_label(false, *k).clicked() {
                    e.base_name = k.to_string();
                    changed = true;
                }
            }
        });
        // the press that picks one takes the focus from the field: the list stays while the pointer is on it
        let over = !changed && list.is_some_and(|l| l.response.contains_pointer());
        ui.data_mut(|d| d.insert_temp(id, over));
        if changed {
            e.notice = None;
            e.found = None;
        }
    }
}
