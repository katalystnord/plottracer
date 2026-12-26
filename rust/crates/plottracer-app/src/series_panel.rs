//! The Series panel: which series is worked on, its color and its name, and on a figure of lines its level and what
//! it can be joined with (`SeriesPanel.tsx`).

use crate::app::PlotTracerApp;
use crate::format::{hex_to_rgb, rgb_to_hex};
use crate::icons::Icon;
use crate::sidebar::heading;
use crate::theme;
use crate::widgets::{name, warning_line};
use egui::{vec2, Color32, EventFilter, FontId, Id, Popup, PopupCloseBehavior, Response, RichText, Sense, Stroke, StrokeKind, TextEdit, Ui};
use plottracer_core::model::math_functions::js;
use plottracer_engine::axes_type_configs::ExportShape;
use plottracer_engine::calibration_session::{DatasetInfo, SERIES_COLOR_PALETTE};
use plottracer_engine::canvas_click_route::EyedropperTarget;
use plottracer_engine::contour_level::ContourLevelSource;

/// What is half typed in the panel, and why something typed was refused. All of it is about one series, and goes
/// with it.
#[derive(Default)]
pub struct SeriesDrafts {
    about: Option<(usize, String, usize)>,
    name_notice: Option<String>,
    level_notice: Option<String>,
    join_notice: Option<String>,
}

/// A one-line field that hands over what was typed when the user is done with it (Enter, or looking away).
pub(crate) struct Field {
    pub(crate) response: Response,
    /// What is in it now, while it is being typed in.
    pub(crate) draft: Option<String>,
    pub(crate) done: Option<String>,
}

pub(crate) fn field(ui: &mut Ui, id: Id, stored: &str, width: f32, look: impl FnOnce(TextEdit<'_>) -> TextEdit<'_>) -> Field {
    let was: Option<String> = ui.data(|d| d.get_temp(id));
    let mut text = was.clone().unwrap_or_else(|| stored.to_string());
    let edit = TextEdit::singleline(&mut text).id(id).desired_width(width).event_filter(EventFilter { escape: true, horizontal_arrows: true, ..Default::default() });
    let response = ui.add(look(edit));
    if response.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, text.clone()));
        return Field { response, draft: Some(text), done: None };
    }
    if was.is_some() {
        ui.data_mut(|d| d.remove::<String>(id));
    }
    Field { response, draft: None, done: was.map(|_| text) }
}

impl PlotTracerApp {
    pub(crate) fn series_panel(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        heading(ui, "Series");
        let infos = self.w.session.get_dataset_infos();
        let Some(active) = infos.iter().find(|i| i.active).cloned() else { return };
        let about = (active.index, active.name.clone(), infos.len());
        if self.sidebar_state.drafts.about.as_ref() != Some(&about) {
            self.sidebar_state.drafts = SeriesDrafts { about: Some(about), ..Default::default() };
        }

        // a heatmap's record is its cells, which belong to no series: no count of points there
        let counts = self.w.session.records_points();
        let title = |i: &DatasetInfo| if counts { format!("{} ({})", i.name, i.point_count) } else { i.name.clone() };
        let mut go_to = None;
        let usual = std::mem::replace(&mut ui.spacing_mut().interact_size.y, 30.0);
        let list = crate::widgets::on_white(ui, theme::BORDER, |ui| egui::ComboBox::from_id_salt("series").width(ui.available_width()).height(360.0).selected_text(title(&active)).icon(crate::widgets::chevron).show_ui(ui, |ui| {
            for i in &infos {
                if ui.selectable_label(i.active, title(i)).clicked() {
                    go_to = Some(i.index);
                }
            }
        }));
        ui.spacing_mut().interact_size.y = usual;
        name(ui, &list.response, "Active series");
        if let Some(i) = go_to {
            self.w.select_series(i);
            return;
        }

        ui.horizontal(|ui| {
            self.color_button(ui, &active);
            let delete = infos.len() > 1;
            let room = ui.available_width() - if delete { 62.0 } else { 0.0 };
            let f = field(ui, Id::unique("series-name"), &active.name, room.max(80.0), |t| t);
            name(ui, &f.response, "Series name");
            f.response.on_hover_text("Rename series");
            let drafts = &mut self.sidebar_state.drafts;
            if let Some(d) = &f.draft {
                if *d != active.name || drafts.name_notice.is_some() {
                    // said while it is typed, beside the field that caused it
                    drafts.name_notice = if js::trim(d) == active.name { None } else { self.w.session.dataset_name_error(active.index, d) };
                }
            }
            if let Some(typed) = f.done {
                drafts.name_notice = self.w.commit_series_name(active.index, &typed);
            }
            if delete && ui.button("Delete").on_hover_text("Delete this series").clicked() {
                self.w.request_delete_series(active.index);
            }
        });

        if self.w.session.get_export_shape() == ExportShape::Contour {
            self.level_row(ui, active.index);
        }
        self.shape_part(ui);
        let others = self.w.other_lines();
        if !others.is_empty() {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Join with").size(theme::SMALL).color(theme::TEXT_SECONDARY));
                let mut other = None;
                let c = crate::widgets::on_white(ui, theme::CONTROL_EDGE, |ui| egui::ComboBox::from_id_salt("series-join").selected_text("choose a line\u{2026}").icon(crate::widgets::chevron).show_ui(ui, |ui| {
                    for (i, n) in &others {
                        if ui.selectable_label(false, n).clicked() {
                            other = Some(*i);
                        }
                    }
                }));
                name(ui, &c.response, "Join with");
                c.response.on_hover_text("Join this line with another into one line: their nearest ends are joined and the gap between them is bridged");
                if let Some(o) = other {
                    self.sidebar_state.drafts.join_notice = self.w.join_with(o);
                }
            });
        }
        let d = &self.sidebar_state.drafts;
        for n in [&d.join_notice, &d.level_notice, &d.name_notice].into_iter().flatten() {
            warning_line(ui, &mut self.icons, n);
        }
    }

    fn color_button(&mut self, ui: &mut Ui, active: &DatasetInfo) {
        let (rect, button) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
        ui.painter().rect(rect, 4.0, theme::rgb(active.color), theme::line(Color32::from_black_alpha(64)), StrokeKind::Inside);
        button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Series color"));
        let button = button.on_hover_text("Series color");
        let now = rgb_to_hex(active.color);
        let mut pick: Option<[f64; 3]> = None;
        let mut pipette = false;
        let mut typing = false;
        let popup = Popup::from_toggle_button_response(&button).close_behavior(PopupCloseBehavior::CloseOnClickOutside);
        popup.show(|ui| {
            ui.set_width(176.0);
            ui.spacing_mut().item_spacing = vec2(3.0, 8.0);
            ui.horizontal(|ui| {
                for c in SERIES_COLOR_PALETTE {
                    let c = c.map(f64::from);
                    let hex = rgb_to_hex(c);
                    let (rect, r) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::click());
                    let edge = if hex == now { Stroke::new(2.0, theme::TEXT) } else { theme::line(Color32::from_black_alpha(51)) };
                    ui.painter().rect(rect, 3.0, theme::rgb(c), edge, StrokeKind::Inside);
                    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, hex == now, &hex));
                    if r.on_hover_text(&hex).clicked() {
                        pick = Some(c);
                    }
                }
            });
            ui.horizontal(|ui| {
                let f = field(ui, Id::unique("series-color-hex"), &now, 76.0, |t| t.font(FontId::monospace(theme::SMALL)));
                name(ui, &f.response, "Series color, hex");
                f.response.on_hover_text("Series color (hex, e.g. #1f77b4)");
                // only a whole color is one, and it shows at once; leaving the field makes it an undo step
                if let Some(c) = f.draft.as_deref().and_then(hex_to_rgb) {
                    if rgb_to_hex(c) != now {
                        self.w.session.set_dataset_color(active.index, c);
                        self.sidebar_state.color_typed = true;
                    }
                }
                typing = f.draft.is_some();
                let has_image = self.w.image.is_some();
                let icon = self.icons.image(ui.ctx(), Icon::Eyedropper, 16.0).tint(theme::TEXT);
                let b = ui.add_enabled(has_image, egui::Button::image(icon).min_size(vec2(26.0, 26.0)).fill(theme::BG_PRIMARY));
                name(ui, &b, "Take this series\u{2019} color from the image");
                let b = b.on_hover_text("Take this series\u{2019} color from the image").on_disabled_hover_text("Open an image first");
                if b.clicked() {
                    pipette = true;
                    ui.close();
                }
            });
            ui.label(RichText::new("Swatch or hex for a distinct color; the pipette takes it from the figure.").size(theme::SMALL).color(theme::TEXT_LEGEND));
        });
        // however the box was left, by Escape or with its card, what was typed is on the figure and is a step
        if !typing && std::mem::take(&mut self.sidebar_state.color_typed) {
            self.w.commit();
        }
        if let Some(c) = pick {
            if rgb_to_hex(c) != now {
                self.w.session.set_dataset_color(active.index, c);
                self.w.commit();
            }
        }
        if pipette {
            self.w.eyedropper = Some(EyedropperTarget::Series);
        }
    }

    /// A contour line's level: the number printed on it, and what its label was read as.
    fn level_row(&mut self, ui: &mut Ui, index: usize) {
        let level = self.w.session.get_contour_level(index as i64);
        let text = level.as_ref().map_or(String::new(), |l| js::number_to_string(l.value));
        let source = level.as_ref().map(|l| l.source);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Level").size(theme::SMALL).color(theme::TEXT_SECONDARY));
            let f = field(ui, Id::unique("series-level"), &text, 88.0, |t| t.hint_text("not set"));
            name(ui, &f.response, "Level");
            f.response.on_hover_text("This line's contour level - the value printed on it. Leave blank if it has none.");
            if let Some(t) = f.done {
                self.sidebar_state.drafts.level_notice = self.w.commit_level(index, &t);
            }
            let tag = match source {
                Some(ContourLevelSource::Interpolated) => "interpolated",
                Some(ContourLevelSource::Key) => "from color key",
                Some(ContourLevelSource::Label) => "from label",
                _ => "",
            };
            if !tag.is_empty() {
                ui.label(RichText::new(tag).size(theme::SMALL).color(theme::TEXT_LEGEND));
            }
        });
        let Some(read) = self.w.session.get_label_read(index as i64) else { return };
        let say = |t: String| RichText::new(t).size(theme::SMALL).color(theme::TEXT_LEGEND);
        ui.horizontal_wrapped(|ui| match read.value {
            Some(v) => {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(say("The label reads".into()));
                ui.label(say(read.text.clone()).font(theme::bold(theme::SMALL)));
                let used = source == Some(ContourLevelSource::Label) && text == js::number_to_string(v);
                if !used && ui.small_button("Use").on_hover_text("Use what the label reads as this line's level - check it against the figure").clicked() {
                    self.w.use_label_level(index);
                }
            }
            None => {
                let what = if read.text.is_empty() { "could not be read".to_string() } else { format!("read as \u{201c}{}\u{201d}", read.text) };
                let why = read.refused.as_ref().map_or(String::new(), |r| format!(" - not used: {r}"));
                ui.label(say(format!("The label {what}{why}")));
            }
        });
    }
}
