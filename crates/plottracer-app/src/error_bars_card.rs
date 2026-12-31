//! The Error bars card (`ErrorBarsCard.tsx`): error is a property of a series, so it is added to a traced one. The card
//! asks for the series and for the name the caption gives; a drag from a point to its cap, or Find error bars, records.

use crate::app::PlotTracerApp;
use crate::card::{self, small, CardLook};
use crate::overlays::{Gesture, GestureKind, Px};
use crate::places::{append_places, LinePlace, ListedBy, PlaceSort};
use crate::rail::RailTool;
use crate::raster::Raster;
use crate::theme;
use crate::widgets::{auto_button, name, warning_line};
use crate::workspace::Workspace;
use egui::{text::LayoutJob, vec2, Label, Popup, RichText, Sense, TextEdit, TextFormat, Ui};
use plottracer_core::algorithms::error_bar_find::{AbsentWhy, RasterImage};
use plottracer_core::model::math_functions::js;
use plottracer_engine::calibration_session::{AbsentEnd, SeriesErrorFind};
use plottracer_engine::error_relation::resolve_error_target;
use plottracer_engine::tool_mode::ToolMode;

/// The words a caption usually uses and what they stand for, offered and never picked: how a bar looks does not say
/// what it shows.
const KINDS: [(&str, &str); 5] = [
    ("SD", "standard deviation"),
    ("SEM", "standard error of the mean"),
    ("95% CI", "95% confidence interval"),
    ("range", "lowest to highest value"),
    ("IQR", "interquartile range, the middle half of the values"),
];

/// The kinds of error the figure's own words name, as (name, meaning).
pub fn printed_kinds(text: &str) -> Vec<(String, String)> {
    let split = |t: &str| -> Vec<String> { t.split(|c: char| !c.is_alphanumeric() && c != '%').filter(|w| !w.is_empty()).map(str::to_string).collect() };
    // "95 %" is one word, and so are "S.D." and "inter-quartile"
    let words = split(&text.replace(" %", "%").replace('%', "% ").replace("S.D.", "SD ").replace("S.E.M.", "SEM ").replace("S.E.", "SE ").replace("nter-quartile", "nterquartile"));
    let low: Vec<String> = words.iter().map(|w| w.to_lowercase()).collect();
    let mut out: Vec<(String, String)> = Vec::new();
    let mut add = |name: &str, means: &str| {
        if !out.iter().any(|(n, _)| n == name) {
            out.push((name.to_string(), means.to_string()));
        }
    };
    for i in 0..words.len() {
        let next = |k: usize| low.get(i + k).map_or("", String::as_str);
        // the short ones as they are written: "se" and "sd" are also bits of other words
        match words[i].as_str() {
            "SD" => add("SD", KINDS[0].1),
            "SEM" => add("SEM", KINDS[1].1),
            "SE" => add("SE", "standard error"),
            "IQR" => add("IQR", KINDS[4].1),
            _ => {}
        }
        match low[i].as_str() {
            "standard" if next(1).starts_with("deviation") => add("SD", KINDS[0].1),
            "standard" if next(1).starts_with("error") && (next(2), next(3), next(4)) == ("of", "the", "mean") => add("SEM", KINDS[1].1),
            "standard" if next(1).starts_with("error") => add("SE", "standard error"),
            "interquartile" => add("IQR", KINDS[4].1),
            w => {
                let share = w.strip_suffix('%').filter(|n| n.parse::<u8>().is_ok_and(|n| (50..100).contains(&n)));
                if let Some(n) = share.filter(|_| matches!(next(1), "ci" | "cis") || (next(1) == "confidence" && next(2).starts_with("interval"))) {
                    add(&format!("{n}% CI"), &format!("{n}% confidence interval"));
                }
            }
        }
    }
    out
}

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
    /// The kinds of error the figure's own print names.
    pub printed: Vec<(String, String)>,
}

/// The figure's print being read for the kind of its error bars, once for each picture.
#[derive(Default)]
pub struct ReadingKinds {
    of: Option<std::sync::Weak<crate::raster::Raster>>,
    asked: Option<plottracer_models::Asked>,
}

impl Default for ErrorBars {
    fn default() -> Self {
        ErrorBars { target: None, base_name: String::new(), notice: None, found: None, open: true, printed: Vec::new() }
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

const NONE_AT_ALL: &str = "No error bars or bands found on this figure. If it has some, drag from a data point out to its error cap.";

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
            if sr.band.is_some() {
                return sr.absent.clone();
            }
            let once = nowhere(sr);
            sr.absent.iter().filter(|x| x.why == AbsentWhy::RunsOn || (r.expected && !once.contains(&x.side))).cloned().collect()
        };
        let mut places = Vec::new();
        for sr in &r.series {
            for x in &listed(sr) {
                let (n, side) = (&sr.name, x.side);
                let text = match x.why {
                    _ if sr.band.is_some() => format!("{n}: the {side} edge of the band could not be told here. If the figure draws it, drag from the point to it."),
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
            None | Some(ListedBy::Check) => true,
        });
        append_places(&mut self.extraction.places, places);
        let none_at_all = !r.expected && r.series.iter().all(|sr| sr.refusal.is_none() && listed(sr).is_empty());
        let said = r.series.iter().map(|sr| {
            if let Some(why) = &sr.refusal {
                return (format!("{}: {why}", sr.name), true);
            }
            let ends = sr.found + sr.kept;
            let mut parts = Vec::new();
            if let Some(b) = &sr.band {
                parts.push(format!("both edges of its band at {} of {} points", b.whole, b.points));
                if let Some(outer) = &b.outer {
                    parts.push(format!("the wider band around it is recorded as {outer}"));
                }
            } else if ends == 0 {
                parts.push("no error bar ends found".to_string());
            } else {
                parts.push(format!("{} error bar end{} found", sr.found, if sr.found == 1 { "" } else { "s" }));
            }
            if sr.kept > 0 {
                parts.push(format!("{} already placed and left as they were", sr.kept));
            }
            if ends > 0 && sr.band.is_none() {
                parts.extend(nowhere(sr).iter().map(|side| format!("no {side} ones on any point")));
            }
            let listed = listed(sr).len();
            if listed > 0 {
                parts.push(match (&sr.band, listed) {
                    (None, _) => format!("{listed} could not be detected, listed in Places to check"),
                    (_, 1) => "one stretch without an edge, listed in Places to check".to_string(),
                    _ => format!("{listed} stretches without an edge, listed in Places to check"),
                });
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

    /// Error bars found with nobody asking are kept only on a figure that has them: where Auto-extract has seen some, or
    /// on a bar chart, where a stem stands free on a quarter of the bars or more. Whether they were.
    pub(crate) fn record_error_bars_seen(&mut self) -> bool {
        let seen = self.extraction.places.iter().any(|p| matches!(p.from, Some(ListedBy::ErrorBarsSeen(_))));
        if !seen && self.config_id != "bar" {
            return false;
        }
        let Some(img) = self.image.clone() else { return false };
        self.commit();
        let places = self.extraction.places.clone();
        self.find_error_bars();
        let any = self.error_bars.found.is_some() && !self.session.get_error_whiskers().is_empty();
        if any && (seen || self.bars_with_a_free_stem(&img) >= ENOUGH) {
            return true;
        }
        if any {
            self.undo();
        }
        self.extraction.places = places;
        self.error_bars.found = None;
        self.error_bars.notice = None;
        seen
    }

    /// The share of the bars from whose end a stem goes out that is unlike what lies beside it, which is the same on both
    /// sides: the edge of a bar has its bar on one side.
    fn bars_with_a_free_stem(&self, img: &Raster) -> f64 {
        let at = |x: f64, y: f64| {
            let (x, y) = (x.round().clamp(0.0, img.width as f64 - 1.0) as usize, y.round().clamp(0.0, img.height as f64 - 1.0) as usize);
            let i = (y * img.width + x) * 4;
            [0, 1, 2].map(|k| f64::from(img.rgba[i + k]))
        };
        let apart = |a: [f64; 3], b: [f64; 3]| (0..3).map(|k| (a[k] - b[k]).abs()).fold(0.0, f64::max);
        let mut free = std::collections::HashSet::new();
        for w in self.session.get_error_whiskers() {
            let (a, b) = (w.shape.bar.from, w.shape.bar.to);
            let long = (b.x - a.x).hypot(b.y - a.y);
            if long < 4.0 {
                continue;
            }
            let (ux, uy) = ((b.x - a.x) / long, (b.y - a.y) / long);
            // clear of the bar's own edge and of the cap
            let steps: Vec<f64> = (0..).map(|k| 2.0 + f64::from(k)).take_while(|t| *t <= long - 2.0).collect();
            let alone = steps.iter().filter(|&&t| {
                let (x, y) = (a.x + ux * t, a.y + uy * t);
                let beside = [-BESIDE, BESIDE].map(|d| at(x - uy * d, y + ux * d));
                // the stem may lie a pixel off the middle of its bar
                let stem = [-1.0, 0.0, 1.0].map(|d| at(x - uy * d, y + ux * d)).into_iter().fold(0.0, |m, c| f64::max(m, apart(c, beside[0]).min(apart(c, beside[1]))));
                apart(beside[0], beside[1]) <= ALIKE && stem > ALIKE
            });
            if alone.count() * 10 >= steps.len() * 7 {
                free.insert((a.x.round() as i64, a.y.round() as i64));
            }
        }
        let bars: usize = self.session.all_series().iter().map(|d| d.tuples_snapshot().iter().flatten().count()).sum();
        free.len() as f64 / bars.max(1) as f64
    }
}

/// Error bars on this share of the bars are the figure's own. Of 38 published bar charts with an end found, those without
/// error bars had them on at most 1 bar in 18, and those with them on 4 in 9 or more.
const ENOUGH: f64 = 0.25;
/// What lies beside a stem is looked at this far from its middle; colors closer than `ALIKE` are the same.
const BESIDE: f64 = 4.0;
const ALIKE: f64 = 40.0;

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
        let find = auto_button(ui, greyed.is_none(), size, RichText::new("Find error bars and bands").size(12.0));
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

    /// While the card is up, read the figure's own words once: a title may say what its error bars show. No answer is
    /// no more than a list without it.
    pub(crate) fn read_error_kinds(&mut self, ctx: &egui::Context) {
        let k = &mut self.reading_kinds;
        let same = |of: &std::sync::Weak<crate::raster::Raster>, img: &Option<std::sync::Arc<crate::raster::Raster>>| img.as_ref().is_some_and(|i| std::ptr::eq(of.as_ptr(), std::sync::Arc::as_ptr(i)));
        if k.of.as_ref().is_some_and(|of| !same(of, &self.w.image)) {
            *k = ReadingKinds::default();
            self.w.error_bars.printed.clear();
        }
        if let Some(answer) = k.asked.as_mut().and_then(|p| p.poll()) {
            k.asked = None;
            if let Ok(plottracer_models::Answer::Words(words)) = answer {
                self.w.error_bars.printed = printed_kinds(&words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" "));
            }
        }
        if self.w.mode != ToolMode::ErrorBars || k.of.is_some() {
            return;
        }
        let (Some(models), Some(img)) = (&self.suggesting.models, self.w.image.clone()) else { return };
        k.of = Some(std::sync::Arc::downgrade(&img));
        let size = (img.width, img.height);
        let part = plottracer_engine::image_edit::CropRect { x: 0.0, y: 0.0, width: size.0 as f64, height: size.1 as f64 };
        let wake = ctx.clone();
        k.asked = Some(models.put(plottracer_models::Question::Words { part, whiten: false }, img, size, move || wake.request_repaint()));
    }

    /// Free text, and a list of the usual kinds with what each stands for; what the figure itself prints comes first.
    fn error_name_field(&mut self, ui: &mut Ui) {
        let e = &mut self.w.error_bars;
        let arrow = 28.0;
        let r = crate::widgets::on_white(ui, theme::BORDER, |ui| {
            let margin = egui::Margin { right: arrow as i8, ..egui::Margin::symmetric(4, 2) };
            ui.add(TextEdit::singleline(&mut e.base_name).margin(margin).hint_text(RichText::new("from the caption\u{2026}").size(theme::SMALL)).desired_width(f32::INFINITY).font(theme::font(theme::SMALL)))
        });
        name(ui, &r, "Name");
        let at = egui::Rect::from_min_max(egui::pos2(r.rect.right() - arrow, r.rect.top()), r.rect.max);
        let list_button = ui.interact(at, r.id.with("arrow"), Sense::click()).on_hover_cursor(egui::CursorIcon::Default);
        list_button.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, "Kinds of error bars"));
        crate::widgets::chevron(ui, at, ui.style().interact(&list_button), false);
        if list_button.clicked() {
            r.request_focus();
        }
        let mut changed = r.changed();
        let usual = KINDS.iter().map(|(n, m)| (n.to_string(), m.to_string())).filter(|(n, _)| !e.printed.iter().any(|(p, _)| p == n));
        let offers: Vec<(String, String, bool)> = e.printed.iter().cloned().map(|(n, m)| (n, m, true)).chain(usual.map(|(n, m)| (n, m, false))).collect();
        let id = r.id.with("kinds");
        let over_list = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
        let open = r.has_focus() || list_button.clicked() || over_list;
        let list = Popup::from_response(&r).id(id).open(open).width(r.rect.width()).show(|ui| {
            for (kind, means, printed) in &offers {
                let mut row = LayoutJob::default();
                let mut put = |t: &str, font, color| row.append(t, 0.0, TextFormat { font_id: font, color, ..Default::default() });
                put(kind, theme::bold(theme::SMALL), theme::TEXT);
                put(&format!("  {means}"), theme::font(theme::SMALL), theme::TEXT_LEGEND);
                if *printed {
                    put("\nprinted in the figure", theme::font(theme::SMALL), theme::PRIMARY);
                }
                if ui.selectable_label(*kind == e.base_name, row).clicked() {
                    e.base_name = kind.clone();
                    changed = true;
                }
            }
            hint(ui, "The figure\u{2019}s caption usually says which.");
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
