//! The connected agent on screen (`AgentStrip.tsx`): along the bottom of the canvas, which agent, what it waits for,
//! what it points at and the steps it took, with the person's answers. After a Disconnect it says the agent is kept
//! out, with the way back. And in Settings, where an agent connects (`AgentConnection` in `SettingsMenu.tsx`).

use crate::app::PlotTracerApp;
use crate::icons::Icons;
use crate::mcp::marks::strip_text;
use crate::mcp::rounds::Mode;
use crate::mcp::{Agents, Waiting};
use crate::theme;
use crate::widgets::{name, warning_line};
use egui::text::{LayoutJob, TextFormat};
use egui::{pos2, vec2, Align, Color32, CornerRadius, FontId, Frame, Label, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder};
use plottracer_engine::calibration_preview::LIVE_STEP_COLOR;

enum Press {
    Disconnect,
    LetIn,
    Mode(Mode),
    Pause,
    Resume,
    Approve,
    UndoRound,
}

/// Sentences of several inks and weights that wrap as one.
struct Words(LayoutJob);

impl Words {
    fn new() -> Words {
        Words(LayoutJob::default())
    }

    fn add(mut self, text: &str, font: FontId, color: Color32) -> Words {
        self.0.append(text, 0.0, TextFormat { font_id: font, color, ..Default::default() });
        self
    }

    fn plain(self, text: &str) -> Words {
        self.add(text, theme::font(theme::REGULAR), theme::TEXT)
    }

    fn bold(self, text: &str) -> Words {
        self.add(text, theme::bold(theme::REGULAR), theme::TEXT)
    }
}

/// A row across the canvas: the words, wrapped beside the buttons at its right end. As high as what it holds.
fn row(ui: &mut Ui, fill: Color32, signed: bool, words: Words, buttons: impl FnOnce(&mut Ui)) {
    let id = ui.next_auto_id().with("buttons");
    // measured as they are drawn, so known from the pass before
    let taken: f32 = ui.data(|d| d.get_temp(id)).unwrap_or(0.0);
    let mut job = words.0;
    let width = ui.available_width();
    let sign = if signed { 22.0 } else { 0.0 };
    let gap = if taken > 0.0 { 10.0 } else { 0.0 };
    job.wrap.max_width = (width - 24.0 - sign - gap - taken).max(80.0);
    let galley = ui.painter().layout_job(job);
    let height = galley.size().y.max(if taken > 0.0 { 24.0 } else { 0.0 });
    let (rect, _) = ui.allocate_exact_size(vec2(width, height + 8.0), Sense::hover());
    ui.painter().rect_filled(rect, 0, fill);
    ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, theme::BORDER));
    let inner = rect.shrink2(vec2(12.0, 4.0));
    // a child of its own: put here, the words would end the row at their own lower edge
    let at = Rect::from_min_size(pos2(inner.left() + sign, inner.center().y - galley.size().y / 2.0), galley.size());
    ui.new_child(UiBuilder::new().max_rect(at)).add(Label::new(galley));
    if signed {
        robot(ui, pos2(inner.left() + 7.0, inner.center().y));
    }
    let mut right = ui.new_child(UiBuilder::new().max_rect(inner).layout(Layout::right_to_left(Align::Center)));
    right.spacing_mut().item_spacing.x = 6.0;
    let before = right.min_rect().width();
    buttons(&mut right);
    let now = right.min_rect().width() - before;
    if (now - taken).abs() > 0.5 {
        ui.data_mut(|d| d.insert_temp(id, now));
        ui.ctx().request_discard("the agent strip's buttons");
    }
}

/// The agent's sign: the web app's robot, which no font here has.
fn robot(ui: &Ui, at: Pos2) {
    let (p, ink) = (ui.painter(), Stroke::new(1.3, theme::TEXT_SECONDARY));
    p.rect_stroke(Rect::from_center_size(at + vec2(0.0, 1.5), vec2(12.0, 9.0)), 2, ink, StrokeKind::Middle);
    p.line_segment([at + vec2(0.0, -3.0), at + vec2(0.0, -6.0)], ink);
    p.circle_filled(at + vec2(0.0, -6.5), 1.3, theme::TEXT_SECONDARY);
    for x in [-2.7, 2.7] {
        p.circle_filled(at + vec2(x, 1.0), 1.2, theme::TEXT_SECONDARY);
    }
}

fn segment(ui: &mut Ui, label: &str, on: bool, left: bool) -> bool {
    let (fill, ink) = if on { (theme::PRIMARY, Color32::WHITE) } else { (theme::BG_PANEL, theme::TEXT) };
    let r = theme::RADIUS.nw;
    let round = if left { CornerRadius { nw: r, sw: r, ..CornerRadius::ZERO } } else { CornerRadius { ne: r, se: r, ..CornerRadius::ZERO } };
    let b = egui::Button::new(RichText::new(label).color(ink)).fill(fill).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(round).selected(on);
    ui.add(b).clicked()
}

impl PlotTracerApp {
    pub(crate) fn agent_strip(&mut self, ctx: &egui::Context, canvas: Rect) {
        let status = self.agents.status();
        if !status.listening() || (status.client.is_none() && !status.blocked) {
            return;
        }
        let mut press = None;
        let area = egui::Area::new(egui::Id::unique("agent-strip")).order(egui::Order::Foreground).pivot(egui::Align2::LEFT_BOTTOM).fixed_pos(canvas.left_bottom());
        let shown = area.constrain(false).show(ctx, |ui| {
            ui.set_width(canvas.width());
            ui.spacing_mut().item_spacing.y = 0.0;
            press = self.agent_rows(ui);
        });
        // it stands on the canvas's lower edge by its height, known once it is drawn
        let height = shown.response.rect.height();
        let id = egui::Id::unique("agent-strip-height");
        if ctx.data(|d| d.get_temp::<f32>(id)) != Some(height) {
            ctx.data_mut(|d| d.insert_temp(id, height));
            ctx.request_discard("the agent strip's height");
        }
        match press {
            Some(Press::Disconnect) => self.agents.disconnect(),
            Some(Press::LetIn) => self.agents.allow_reconnect(),
            Some(Press::UndoRound) => self.undo_agent_round(),
            Some(p) => {
                let Some((_, r)) = &mut self.agents.rounds else { return };
                match p {
                    Press::Mode(m) => r.set_mode(m),
                    Press::Pause => r.pause(),
                    Press::Resume => r.resume(),
                    _ => r.approve(),
                }
            }
            None => return,
        }
        ctx.request_repaint();
    }

    fn agent_rows(&self, ui: &mut Ui) -> Option<Press> {
        let mut press = None;
        let Some(client) = self.agents.client() else {
            let words = Words::new().plain("Agent disconnected. No agent can connect again until you let it.");
            row(ui, theme::BG_PANEL, true, words, |ui| {
                if ui.button("Let it reconnect").clicked() {
                    press = Some(Press::LetIn);
                }
            });
            return press;
        };
        let since = chrono::DateTime::<chrono::Local>::from(client.since).format("%H:%M");
        let mut words = Words::new().plain("Agent connected: ").bold(&client.name).plain(&format!(", since {since}. Every step it takes shows here."));
        if self.agents.calibrated_by_agent(&self.w) {
            words = words.bold(" It calibrated this figure itself").plain("; no person has checked the calibration.");
        }
        if let Some(w) = self.agent_waiting() {
            words = words.bold(" It is waiting for you").plain(match w {
                Waiting::Check => ": its calibration points are placed. Check them, and press Calibrate.",
                Waiting::Calibrate => " to calibrate this figure.",
            });
        }
        let v = self.agents.rounds.as_ref().map(|(_, r)| r.view());
        row(ui, theme::BG_PANEL, true, words, |ui| {
            if ui.button("Disconnect").clicked() {
                press = Some(Press::Disconnect);
            }
            let Some(v) = &v else { return };
            if ui.button(if v.paused { "Resume" } else { "Pause" }).clicked() {
                press = Some(if v.paused { Press::Resume } else { Press::Pause });
            }
            let mut mode = None;
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                if segment(ui, "Automatic", v.mode == Mode::Automatic, false) {
                    mode = Some(Mode::Automatic);
                }
                if segment(ui, &format!("In rounds of {}", v.size), v.mode == Mode::Rounds, true) {
                    mode = Some(Mode::Rounds);
                }
            });
            if let Some(m) = mode {
                press = Some(Press::Mode(m));
            }
        });
        if let Some(m) = self.agents.marks_up(&self.w) {
            let t = strip_text(&m.marks);
            let words = Words::new()
                .add(&t.head, theme::bold(theme::REGULAR), theme::hex(LIVE_STEP_COLOR))
                .add(&format!(" {}", t.items), theme::font(theme::REGULAR), theme::TEXT_SECONDARY)
                .add(&format!(" {}", t.hint), theme::font(theme::SMALL), theme::TEXT_SECONDARY);
            row(ui, theme::BG_PANEL, false, words, |_| {});
        }
        let Some(v) = v else { return press };
        let n = v.steps.len();
        if !(v.paused || v.waiting || (v.mode == Mode::Rounds && n > 0)) {
            return press;
        }
        let steps = |n: usize| if n == 1 { "step" } else { "steps" };
        let mut words = if v.paused {
            Words::new().bold("Paused.").plain(" The agent's next step waits until you resume.")
        } else if v.waiting {
            Words::new().bold(&format!("The agent has taken {n} {} and is waiting for you.", steps(n)))
        } else {
            Words::new().plain(&format!("Round: {n} of {} {}.", v.size, steps(v.size)))
        };
        if n > 0 {
            let list: Vec<String> = v.steps.iter().enumerate().map(|(i, s)| format!("{}. {s}", i + 1)).collect();
            words = words.add(&format!(" {}", list.join(" \u{b7} ")), theme::font(theme::REGULAR), theme::TEXT_SECONDARY);
        }
        let answers = v.waiting && !v.paused;
        let refused = self.undo_round_refusal().filter(|_| answers);
        row(ui, if v.waiting || v.paused { theme::SELECTED_ROW } else { theme::BG_PANEL }, false, words, |ui| {
            if !answers {
                return;
            }
            if ui.button("Continue automatically").clicked() {
                press = Some(Press::Mode(Mode::Automatic));
            }
            let tip = refused.map_or_else(|| format!("Take back these {n} steps"), str::to_string);
            if ui.add_enabled(refused.is_none(), egui::Button::new("Undo this round")).on_hover_text(&tip).on_disabled_hover_text(&tip).clicked() {
                press = Some(Press::UndoRound);
            }
            if ui.button("Approve and continue").clicked() {
                press = Some(Press::Approve);
            }
        });
        if let Some(why) = refused {
            row(ui, theme::BG_PANEL, false, Words::new().add(why, theme::font(theme::SMALL), theme::TEXT_SECONDARY), |_| {});
        }
        press
    }
}

/// Where an agent connects and what to paste into it, shown while the switch is on: turning it on is visibly what
/// made the address exist.
pub(crate) fn connection(ui: &mut Ui, icons: &mut Icons, agents: &Agents) {
    let small = |t: &str, ink| Label::new(RichText::new(t).size(theme::SMALL).color(ink)).wrap();
    ui.add_space(4.0);
    if let Some(why) = agents.status().error {
        warning_line(ui, icons, &why);
        return;
    }
    let Some((url, json)) = agents.config() else {
        ui.add(small("Starting\u{2026}", theme::TEXT_LEGEND));
        return;
    };
    let mono = FontId::monospace(theme::SMALL);
    let words = Words::new().add("Listening on this computer only, at ", theme::font(theme::SMALL), theme::TEXT).add(&url, mono.clone(), theme::TEXT);
    ui.add(Label::new(words.0).wrap());
    ui.add_space(2.0);
    ui.add(small("To connect an agent, give it these MCP settings:", theme::TEXT));
    Frame::new().fill(theme::BG_PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(theme::RADIUS).inner_margin(Margin::symmetric(6, 4)).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        let r = ui.add(Label::new(RichText::new(&json).font(mono).color(theme::TEXT)).wrap());
        name(ui, &r, "The MCP settings");
    });
    ui.add_space(2.0);
    if ui.add(egui::Button::new("Copy settings").min_size(vec2(0.0, 22.0))).clicked() {
        ui.ctx().copy_text(json);
    }
    ui.add(small("The token in it is the key: only a client holding it can connect, and a web page never can.", theme::TEXT_LEGEND));
}
