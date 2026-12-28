//! The keyboard: which key does what is the engine's ladder (`keyboard_actions`); here it is carried out. Also the
//! Alt key tips, which show each control's own shortcut on the control itself.

use crate::app::PlotTracerApp;
use crate::rail::RailTool;
use crate::theme;
use crate::workspace::Workspace;
use egui::{pos2, vec2, Align2, Color32, Context, Event, Key, Modifiers, Pos2, StrokeKind};
use plottracer_core::model::measurement_values::RecordedMeasureTool;
use plottracer_engine::keyboard_actions::{is_nudge_release, resolve_key_down, KeyAction, KeyPress, KeyboardState};
use plottracer_engine::tool_mode::ToolMode;

/// The key as the engine's ladder names it; None for one it knows nothing about.
fn web_name(k: Key) -> Option<&'static str> {
    Some(match k {
        Key::ArrowUp => "ArrowUp",
        Key::ArrowDown => "ArrowDown",
        Key::ArrowLeft => "ArrowLeft",
        Key::ArrowRight => "ArrowRight",
        Key::Delete => "Delete",
        Key::Backspace => "Backspace",
        Key::Enter => "Enter",
        Key::Escape => "Escape",
        Key::Z => "z",
        Key::Y => "y",
        Key::H => "h",
        Key::Q => "q",
        Key::W => "w",
        Key::Num0 => "0",
        Key::Num1 => "1",
        Key::Num2 => "2",
        Key::Num3 => "3",
        Key::Num4 => "4",
        Key::Num5 => "5",
        Key::Num6 => "6",
        Key::Num7 => "7",
        Key::Num8 => "8",
        Key::Num9 => "9",
        _ => return None,
    })
}

/// A shortcut as it is printed: spelled out on Windows and Linux, in glyphs on macOS.
pub fn shortcut(key: &str, shift: bool) -> String {
    if cfg!(target_os = "macos") {
        format!("\u{2318}{}{key}", if shift { "\u{21e7}" } else { "" })
    } else {
        format!("Ctrl+{}{key}", if shift { "Shift+" } else { "" })
    }
}

/// Redo's: Ctrl+Y, or the shifted Z on macOS.
pub fn redo_shortcut() -> String {
    if cfg!(target_os = "macos") { shortcut("Z", true) } else { shortcut("Y", false) }
}

const TIPS: &str = "key-tips";

/// Are the key tips on screen?
pub fn tips_shown(ctx: &Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(egui::Id::unique(TIPS))).unwrap_or(false)
}

/// Put a control's shortcut on it while Alt has asked for them. `at`: the chip's corner; `align` says which corner.
/// The chip of a greyed control is as faint as the control.
pub fn tip(ctx: &Context, at: Pos2, align: Align2, text: &str, enabled: bool) {
    if text.is_empty() || !tips_shown(ctx) {
        return;
    }
    // over the cards the control may stand on, and under every menu
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::unique("key-tip-chips")));
    let faint = |c: Color32| if enabled { c } else { c.gamma_multiply(crate::widgets::REFUSED) };
    let g = p.layout_no_wrap(text.to_string(), theme::bold(9.0), faint(Color32::WHITE));
    let r = align.anchor_size(at, g.size() + vec2(8.0, 2.0));
    p.rect(r, 3.0, faint(theme::PRIMARY), theme::line(faint(Color32::WHITE)), StrokeKind::Outside);
    p.galley(r.min + vec2(4.0, 1.0), g, faint(Color32::WHITE));
}

/// The chip of a control in the top bar: over its right top corner.
pub fn bar_tip(ctx: &Context, control: egui::Rect, text: &str, enabled: bool) {
    tip(ctx, pos2(control.right() + 5.0, control.top() - 4.0), Align2::RIGHT_TOP, text, enabled);
}

impl PlotTracerApp {
    fn follow_key_tips(&self, ctx: &Context) {
        let id = egui::Id::unique(TIPS);
        let mut on = tips_shown(ctx);
        ctx.input(|i| {
            for e in &i.events {
                match e {
                    // Alt alone. AltGr is Ctrl+Alt, and it types characters.
                    Event::ModifiersChanged(m) if m.alt => on = !m.ctrl && !m.shift && !m.command,
                    Event::Key { pressed: true, .. } | Event::PointerButton { pressed: true, .. } | Event::WindowFocused(false) => on = false,
                    _ => {}
                }
            }
        });
        ctx.data_mut(|d| d.insert_temp(id, on));
    }

    pub(crate) fn keys(&mut self, ctx: &Context) {
        self.follow_key_tips(ctx);
        // Ctrl with plus, minus and 0 zooms the figure, never the window's own controls
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let typing = ctx.egui_wants_keyboard_input();
        let asking = self.is_asking();
        let events: Vec<(Key, bool, bool, Modifiers)> = ctx.input(|i| {
            let key = |e: &Event| if let Event::Key { key, pressed, repeat, modifiers, .. } = e { Some((*key, *pressed, *repeat, *modifiers)) } else { None };
            i.events.iter().filter_map(key).collect()
        });
        for (key, pressed, repeat, m) in events {
            if !pressed {
                if web_name(key).is_some_and(|n| is_nudge_release(n, self.w.canvas.nudged)) {
                    self.w.canvas.nudged = false;
                    self.w.commit();
                }
                continue;
            }
            if asking {
                continue;
            }
            if m.command {
                if repeat && !matches!(key, Key::Equals | Key::Plus | Key::Minus | Key::Z | Key::Y) {
                    continue;
                }
                if self.accelerator(key, m.shift) {
                    continue;
                }
            }
            // an open list, menu or button that has the keyboard takes Enter, Escape and the arrows itself
            let held = matches!(key, Key::Enter | Key::Escape | Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight);
            if held && egui::Popup::is_any_open(ctx) {
                continue;
            }
            // an open flyout takes Escape: it closes, and what is picked on the figure stays picked
            if key == Key::Escape && self.rail_state.flyout.take().is_some() {
                continue;
            }
            if key == Key::Enter && ctx.memory(|mem| mem.focused().is_some()) {
                continue;
            }
            if key == Key::Enter && !typing && self.w.next_shape_by_key() {
                continue;
            }
            let Some(name) = web_name(key) else { continue };
            let press = KeyPress { key: name, shift_key: m.shift, ctrl_key: m.ctrl || (m.command && !m.mac_cmd), meta_key: m.mac_cmd, target_is_text_field: typing };
            if let Some(action) = self.w.key_action(&press) {
                self.perform(action);
            }
        }
    }

    /// The keys the menu bar of the web app holds. They work inside a text field too.
    fn accelerator(&mut self, key: Key, shift: bool) -> bool {
        match (key, shift) {
            (Key::Equals | Key::Plus, _) => self.w.zoom(1.25),
            (Key::Minus, _) => self.w.zoom(0.8),
            (Key::Num0, false) => self.w.fit(),
            (Key::Num1, false) => self.w.zoom_to(1.0),
            _ => return false,
        }
        true
    }

    fn perform(&mut self, action: KeyAction) {
        let w = &mut self.w;
        match action {
            KeyAction::Undo => w.undo(),
            KeyAction::Redo => w.redo(),
            KeyAction::ApplyCrop => w.apply_crop(),
            KeyAction::CancelCrop => w.image_editing.cancel_crop(),
            KeyAction::FinishArea => w.finish_area(),
            KeyAction::CloseContextMenu => w.canvas.menu = None,
            KeyAction::AbandonPendingMeasure => w.ruler.abandon(),
            KeyAction::ClearMarquee => {
                w.selected.clear();
                w.canvas.lines.clear();
            }
            KeyAction::ClearActivePoint => w.active_point = None,
            KeyAction::ClearActiveHandle => w.active_handle = None,
            KeyAction::ClearActiveMeasure => w.ruler.active = None,
            KeyAction::NudgeHandle { handle_key, dx, dy } => {
                if let Some((x, y)) = w.session.get_placed_points().get(&handle_key).map(|p| (p.px, p.py)) {
                    w.session.update_calib_point_pixel(&handle_key, x + dx, y + dy);
                    w.canvas.nudged = true;
                }
            }
            KeyAction::NudgeMeasure { dx, dy } => {
                w.nudge_measure(dx, dy);
                w.canvas.nudged = true;
            }
            KeyAction::NudgeSelection { dx, dy } => {
                if w.canvas.lines.is_empty() {
                    let which = w.selected.clone();
                    w.nudge_points(&which, dx, dy);
                } else {
                    let which: Vec<(usize, i64)> = w.canvas.lines.iter().filter_map(|&(i, p)| Some((usize::try_from(i).ok()?, p))).collect();
                    w.session.nudge_selection(&which, dx, dy);
                    w.canvas.nudged = true;
                }
            }
            KeyAction::NudgePoint { index, dx, dy } => w.nudge_points(&[index], dx, dy),
            KeyAction::DeleteSelection => w.delete_selection(),
            KeyAction::DeletePoint => w.delete_active_point(),
            KeyAction::DeleteMeasurement => {
                if let Some((id, _)) = w.ruler.active.clone() {
                    w.delete_measurement(&id);
                }
            }
            KeyAction::SelectPoint { index } => {
                w.active_point = Some(index);
                w.canvas.picked = Some(index);
            }
            KeyAction::ToggleMarks => w.marks_hidden = !w.marks_hidden,
            KeyAction::SetMode { mode } => self.press_rail(if mode == ToolMode::Calibrate { RailTool::Calibrate } else { RailTool::Pan }),
            KeyAction::SelectTool => {
                self.press_rail(RailTool::Select);
                self.w.canvas.select_open = false;
            }
            KeyAction::ToggleImageEdit => self.press_rail(RailTool::ImageEdit),
            KeyAction::ToggleDataExtraction => self.press_rail(RailTool::DataExtraction),
            KeyAction::ToggleLegend => self.press_rail(RailTool::Legend),
            KeyAction::ToggleErrorBars => self.press_rail(RailTool::ErrorBars),
            KeyAction::ToggleMeasure => self.press_rail(RailTool::Measure),
            KeyAction::Click { selector } => {
                if selector.contains("curve-fit") {
                    self.press_rail(RailTool::CurveFit);
                } else if selector.contains("geometry") {
                    self.press_rail(RailTool::Geometry);
                } else if self.w.session.get_current_step().is_none() {
                    self.w.run_calibration();
                }
            }
            KeyAction::Consume => {}
        }
    }
}

impl Workspace {
    fn key_action(&self, press: &KeyPress) -> Option<KeyAction> {
        let tool = match self.ruler.tool {
            RecordedMeasureTool::Area => "area",
            _ => "",
        };
        let state = KeyboardState {
            mode: self.mode,
            measure_tool: Some(tool),
            figure_captured: self.figure_captured,
            canvas_has_image: self.image.is_some(),
            marks_hidden: self.marks_hidden,
            is_calibrated: self.session.is_calibrated(),
            has_crop_rect: self.image_editing.crop_rect.is_some(),
            crop_mode: self.image_editing.crop_armed,
            ctx_menu_open: self.canvas.menu.is_some(),
            setting_scale: self.ruler.setting_scale,
            pending_measure_count: self.ruler.pending.len(),
            selected_point_count: self.selected_count(),
            active_point_index: self.active_point,
            active_handle_key: self.active_handle.as_deref(),
            has_active_measure: self.ruler.active.is_some(),
            canvas_scale: self.view.scale,
            data_point_roles: &|| self.session.get_data_point_roles(),
            has_any_points: &|| self.session.get_dataset_infos().iter().any(|d| d.point_count > 0),
        };
        resolve_key_down(press, &state).map(|r| r.action)
    }

    fn nudge_points(&mut self, which: &[usize], dx: f64, dy: f64) {
        let pts = self.session.get_data_points();
        for &i in which {
            if let Some(p) = pts.get(i) {
                self.session.update_data_point_pixel(i as i64, p.px + dx, p.py + dy);
                self.canvas.nudged = true;
            }
        }
    }
}
