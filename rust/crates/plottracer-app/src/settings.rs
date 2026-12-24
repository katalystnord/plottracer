//! The user's settings (`ui/src/settings.ts`, `panels/SettingsMenu.tsx`): preferences that outlive a session, never
//! part of a project. The file is the Electron app's own (`settings.json` in the same folder, the same keys), so
//! what was set there holds here.

use crate::app::PlotTracerApp;
use crate::panel;
use crate::theme;
use crate::widgets::{checkbox, name, radio};
use egui::{vec2, Align, Layout, RichText, TextEdit, Ui};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub color_tolerance: f64,
    pub flood_fill_threshold: f64,
    pub grid_removal_tolerance: f64,
    pub points_per_trace: f64,
    pub read_contour_labels: bool,
    pub label_confidence: f64,
    pub export_full_precision: bool,
    pub decimal_comma: bool,
    pub agents_enabled: bool,
    /// The folder an agent may open figures from and save into; empty for none.
    pub agent_folder: String,
    pub agent_may_save: bool,
    pub agent_may_calibrate: bool,
    /// "rounds" or "automatic".
    pub agent_start_mode: String,
    pub agent_round_size: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            color_tolerance: 60.0,
            flood_fill_threshold: 40.0,
            grid_removal_tolerance: 40.0,
            points_per_trace: 500.0,
            read_contour_labels: true,
            label_confidence: 0.8,
            export_full_precision: false,
            decimal_comma: false,
            agents_enabled: false,
            agent_folder: String::new(),
            agent_may_save: false,
            agent_may_calibrate: false,
            agent_start_mode: "rounds".into(),
            agent_round_size: 5.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Switch,
    Folder,
    Choice(&'static [(&'static str, &'static str)]),
    Number { min: f64, max: f64, whole: bool },
}

pub struct Spec {
    /// The key in the file.
    pub key: &'static str,
    pub group: &'static str,
    pub label: &'static str,
    pub explains: &'static str,
    /// Shown only while this switch is on.
    pub under: Option<&'static str>,
    pub kind: Kind,
}

const BYTE: Kind = Kind::Number { min: 1.0, max: 255.0, whole: true };

/// Every setting, in the order the card shows them. The card is drawn from this list.
pub const SPECS: [Spec; 14] = [
    Spec {
        key: "colourTolerance",
        group: "Starting values",
        label: "By colour tolerance",
        explains: "What Auto-extract \u{25b8} By colour starts at. Changing it on the card changes it until the app closes.",
        under: None,
        kind: BYTE,
    },
    Spec {
        key: "floodFillThreshold",
        group: "Starting values",
        label: "Flood fill threshold",
        explains: "What Auto-extract \u{25b8} Flood fill starts at. Changing it on the card changes it until the app closes.",
        under: None,
        kind: BYTE,
    },
    Spec {
        key: "gridRemovalTolerance",
        group: "Starting values",
        label: "Grid removal tolerance",
        explains: "What Grid Removal in the top bar starts at. Changing it there changes it until the app closes.",
        under: None,
        kind: BYTE,
    },
    Spec {
        key: "pointsPerTrace",
        group: "Starting values",
        label: "Points per traced curve",
        explains: "The most points a By colour trace or a Flood fill records, spread evenly along the curve.",
        under: None,
        kind: Kind::Number { min: 10.0, max: 5000.0, whole: true },
    },
    Spec {
        key: "readContourLabels",
        group: "Find lines",
        label: "Read contour labels",
        explains: "On a contour plot, read each line\u{2019}s printed label and offer it as the line\u{2019}s level.",
        under: None,
        kind: Kind::Switch,
    },
    Spec {
        key: "labelConfidence",
        group: "Find lines",
        label: "Label confidence",
        explains: "A label read less surely than this is refused, with the reason shown. Higher refuses more and offers fewer wrong levels.",
        under: None,
        kind: Kind::Number { min: 0.5, max: 0.99, whole: false },
    },
    Spec {
        key: "exportFullPrecision",
        group: "Export",
        label: "Full precision",
        explains: "Start the Export menu with Full precision ticked: every computed digit instead of the figure\u{2019}s own resolution.",
        under: None,
        kind: Kind::Switch,
    },
    Spec {
        key: "decimalComma",
        group: "Export",
        label: "Decimal comma",
        explains: "CSV and TSV write 1,5 instead of 1.5, and CSV separates fields with a semicolon, which is what a spreadsheet set to Swedish or German expects. JSON, the workbooks and the code formats are unchanged.",
        under: None,
        kind: Kind::Switch,
    },
    Spec {
        key: "agentsEnabled",
        group: "Agents",
        label: "Let agents use PlotTracer",
        explains: "An AI agent on this computer can connect over MCP, look at the figure and work in this window; every step it takes shows here. It can capture the figure, pick its graph type and run Automatic axis detection, but it never places a calibration point by hand.",
        under: None,
        kind: Kind::Switch,
    },
    Spec {
        key: "agentFolder",
        group: "Agents",
        label: "Folder agents may open from",
        explains: "An agent can list and open the figures in this folder (and two levels of folders inside it), and nothing outside it.",
        under: Some("agentsEnabled"),
        kind: Kind::Folder,
    },
    Spec {
        key: "agentMaySave",
        group: "Agents",
        label: "Agents may save into the folder",
        explains: "Lets an agent write its exports into that folder. It never writes over an existing file. Off, an export is only handed back to the agent.",
        under: Some("agentsEnabled"),
        kind: Kind::Switch,
    },
    Spec {
        key: "agentMayCalibrate",
        group: "Agents",
        label: "Agents may calibrate without me",
        explains: "Off, after an agent runs Automatic axis detection you check the points and press Calibrate. On, the agent presses Calibrate itself, so a pipeline can run with no one at the machine; the agent and the strip then say no person has checked the calibration. Turning it on also sets An agent starts to Automatic, since no one is there to approve a round.",
        under: Some("agentsEnabled"),
        kind: Kind::Switch,
    },
    Spec {
        key: "agentStartMode",
        group: "Agents",
        label: "An agent starts",
        explains: "In rounds, an agent takes a few steps, then waits for you to approve them, undo them, or let it go on by itself. Automatic, it goes on until you pause it. The strip along the canvas switches it while an agent works.",
        under: Some("agentsEnabled"),
        kind: Kind::Choice(&[("rounds", "In rounds"), ("automatic", "Automatic")]),
    },
    Spec {
        key: "agentRoundSize",
        group: "Agents",
        label: "Steps in a round",
        explains: "How many steps that change the figure an agent takes before it waits for you. Looking at the figure is not a step.",
        under: Some("agentsEnabled"),
        kind: Kind::Number { min: 1.0, max: 50.0, whole: true },
    },
];

fn valid(kind: Kind, n: f64) -> bool {
    matches!(kind, Kind::Number { min, max, whole } if n.is_finite() && n >= min && n <= max && (!whole || n.fract() == 0.0))
}

impl Settings {
    pub fn get(&self, key: &str) -> Value {
        // a whole number is written without a decimal point, as the web app writes it
        let num = |n: f64| if n.fract() == 0.0 { json!(n as i64) } else { json!(n) };
        match key {
            "colourTolerance" => num(self.color_tolerance),
            "floodFillThreshold" => num(self.flood_fill_threshold),
            "gridRemovalTolerance" => num(self.grid_removal_tolerance),
            "pointsPerTrace" => num(self.points_per_trace),
            "readContourLabels" => json!(self.read_contour_labels),
            "labelConfidence" => num(self.label_confidence),
            "exportFullPrecision" => json!(self.export_full_precision),
            "decimalComma" => json!(self.decimal_comma),
            "agentsEnabled" => json!(self.agents_enabled),
            "agentFolder" => json!(self.agent_folder),
            "agentMaySave" => json!(self.agent_may_save),
            "agentMayCalibrate" => json!(self.agent_may_calibrate),
            "agentStartMode" => json!(self.agent_start_mode),
            "agentRoundSize" => num(self.agent_round_size),
            _ => Value::Null,
        }
    }

    /// Take a value if it is one the setting may hold. Returns whether it was taken.
    pub fn set(&mut self, key: &str, v: &Value) -> bool {
        let Some(spec) = SPECS.iter().find(|s| s.key == key) else { return false };
        match (spec.kind, v) {
            (Kind::Switch, Value::Bool(b)) => {
                let slot = match key {
                    "readContourLabels" => &mut self.read_contour_labels,
                    "exportFullPrecision" => &mut self.export_full_precision,
                    "decimalComma" => &mut self.decimal_comma,
                    "agentsEnabled" => &mut self.agents_enabled,
                    "agentMaySave" => &mut self.agent_may_save,
                    "agentMayCalibrate" => &mut self.agent_may_calibrate,
                    _ => return false,
                };
                *slot = *b;
            }
            (Kind::Folder, Value::String(s)) if s.len() <= 4096 => self.agent_folder = s.clone(),
            (Kind::Choice(options), Value::String(s)) if options.iter().any(|(v, _)| v == s) => self.agent_start_mode = s.clone(),
            (Kind::Number { .. }, Value::Number(n)) => {
                let n = n.as_f64().unwrap_or(f64::NAN);
                let slot = match key {
                    "colourTolerance" => &mut self.color_tolerance,
                    "floodFillThreshold" => &mut self.flood_fill_threshold,
                    "gridRemovalTolerance" => &mut self.grid_removal_tolerance,
                    "pointsPerTrace" => &mut self.points_per_trace,
                    "labelConfidence" => &mut self.label_confidence,
                    "agentRoundSize" => &mut self.agent_round_size,
                    _ => return false,
                };
                if !valid(spec.kind, n) {
                    return false;
                }
                *slot = n;
            }
            _ => return false,
        }
        true
    }

    /// One change as the card makes it. Letting agents calibrate alone also starts them in Automatic: no one is
    /// there to approve a round.
    pub fn change(&mut self, key: &str, v: &Value) {
        let was = self.agent_may_calibrate;
        self.set(key, v);
        if key == "agentMayCalibrate" && self.agent_may_calibrate && !was {
            self.agent_start_mode = "automatic".into();
        }
    }

    /// Each key's value where the file holds a good one, the default everywhere else.
    pub fn parse(raw: &Value) -> Settings {
        let mut out = Settings::default();
        for s in &SPECS {
            if let Some(v) = raw.get(s.key) {
                out.set(s.key, v);
            }
        }
        out
    }

    pub fn to_json(&self) -> Value {
        Value::Object(SPECS.iter().map(|s| (s.key.to_string(), self.get(s.key))).collect::<Map<_, _>>())
    }
}

/// The folder the app keeps its own files in. While this app is a preview beside the Electron one it has its own, so
/// that neither writes over the other's settings, scores or agent token; the Electron app's is "plottracer".
pub fn config_dir() -> Option<PathBuf> {
    let var = |k: &str| std::env::var_os(k).map(PathBuf::from).filter(|p| p.is_absolute());
    let base = if cfg!(windows) {
        var("APPDATA")
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|h| h.join("Library/Application Support"))
    } else {
        var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|h| h.join(".config")))
    };
    base.map(|b| b.join("plottracer-rust"))
}

/// A small file of the app's own; None where it is missing or unreadable. In a browser it is kept with the page.
pub fn read_text(dir: &Path, file: &str) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    return crate::web::remembered(&dir.join(file));
    #[cfg(not(target_arch = "wasm32"))]
    std::fs::read_to_string(dir.join(file)).ok()
}

/// Write one. A failed write means this session's change is not kept; it never stops the change taking effect.
pub fn write_text(dir: &Path, file: &str, text: &str) {
    #[cfg(target_arch = "wasm32")]
    crate::web::remember(&dir.join(file), text);
    #[cfg(not(target_arch = "wasm32"))]
    if std::fs::create_dir_all(dir).is_ok() {
        let _ = crate::dialogs::write_whole(&dir.join(file), text.as_bytes());
    }
}

/// A JSON file of the app's own; None where it is missing or unreadable.
pub fn read_own(dir: &Path, file: &str) -> Option<Value> {
    serde_json::from_str(&read_text(dir, file)?).ok()
}

pub fn write_own(dir: Option<&Path>, file: &str, v: &Value) {
    let Some(dir) = dir else { return };
    if let Ok(text) = serde_json::to_string_pretty(v) {
        write_text(dir, file, &text);
    }
}

const FILE: &str = "settings.json";

/// The settings in use and where they are kept. With no folder (a test) nothing is read or written.
#[derive(Default)]
pub struct SettingsStore {
    pub now: Settings,
    pub dir: Option<PathBuf>,
}

impl PlotTracerApp {
    /// Read what the user has stored here, and store changes here from now on.
    pub fn use_config_dir(&mut self, dir: PathBuf) {
        let stored = read_own(&dir, FILE).map_or_else(Settings::default, |v| Settings::parse(&v));
        self.w.challenge.dir = Some(dir.clone());
        self.sidebar_state.use_config_dir(dir.clone());
        self.settings.dir = Some(dir);
        let was = std::mem::replace(&mut self.settings.now, stored);
        self.settings_changed(&was);
    }

    pub fn change_setting(&mut self, key: &str, v: &Value) {
        let was = self.settings.now.clone();
        self.settings.now.change(key, v);
        self.keep_settings(&was);
    }

    fn keep_settings(&mut self, was: &Settings) {
        if self.settings.now != *was {
            write_own(self.settings.dir.as_deref(), FILE, &self.settings.now.to_json());
            self.settings_changed(was);
        }
    }

    /// A changed STARTING value goes into the tool it starts at once, so the card on screen shows it.
    fn settings_changed(&mut self, was: &Settings) {
        let now = &self.settings.now;
        if now.grid_removal_tolerance != was.grid_removal_tolerance {
            self.w.grid_removal.tolerance = now.grid_removal_tolerance;
        }
        if now.export_full_precision != was.export_full_precision {
            self.export_menu.full_precision = None;
        }
    }

    pub(crate) fn settings_menu(&mut self, ui: &mut Ui) {
        let Some(changes) = panel::top_bar_panel(ui, &mut self.icons, crate::icons::Icon::Settings, "Settings", "", 448.0, |ui, icons| {
            let mut changes = Vec::new();
            let mut choose = false;
            let mut last = "";
            for s in &SPECS {
                // no program can reach a page in a browser
                if cfg!(target_arch = "wasm32") && s.group == "Agents" {
                    continue;
                }
                if s.under.is_some_and(|u| self.settings.now.get(u) != json!(true)) {
                    continue;
                }
                if s.group != last {
                    last = s.group;
                    panel::caption(ui, s.group);
                }
                egui::Frame::new().inner_margin(egui::Margin { left: if s.under.is_some() { 22 } else { 0 }, right: 0, top: 3, bottom: 5 }).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    if let Some(v) = row(ui, s, &self.settings.now, &mut choose) {
                        changes.push((s.key, v));
                    }
                    ui.label(RichText::new(s.explains).size(theme::SMALL).color(theme::TEXT_SECONDARY));
                    if s.key == "agentsEnabled" && self.settings.now.agents_enabled {
                        crate::agent_strip::connection(ui, icons, &self.agents);
                    }
                });
            }
            panel::rule(ui);
            let mut restore = false;
            ui.horizontal(|ui| {
                ui.label(RichText::new("Settings are kept on this computer, never in a project file.").size(theme::SMALL).color(theme::TEXT_LEGEND));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let same = self.settings.now == Settings::default();
                    let tip = if same { "Every setting is at its default" } else { "Put every setting back to its default" };
                    restore = ui.add_enabled(!same, egui::Button::new("Restore defaults")).on_hover_text(tip).on_disabled_hover_text(tip).clicked();
                });
            });
            (changes, restore, choose)
        }) else {
            return;
        };
        for (key, v) in changes.0 {
            self.change_setting(key, &v);
        }
        self.agents.choose_folder |= changes.2;
        if changes.1 {
            let was = std::mem::take(&mut self.settings.now);
            self.keep_settings(&was);
        }
    }
}

fn bold(text: &str) -> RichText {
    RichText::new(text).font(theme::bold(theme::REGULAR))
}

/// One setting's control. The new value, when it was changed.
/// `choose` is set when the folder's own picker is asked for.
fn row(ui: &mut Ui, s: &Spec, now: &Settings, choose: &mut bool) -> Option<Value> {
    let value = now.get(s.key);
    let mut out = None;
    match s.kind {
        Kind::Switch => {
            let mut on = value == json!(true);
            if checkbox(ui, true, &mut on, bold(s.label)).changed() {
                out = Some(json!(on));
            }
        }
        Kind::Folder => {
            ui.label(bold(s.label));
            let folder = value.as_str().unwrap_or("");
            let (text, ink) = if folder.is_empty() { ("None chosen - agents cannot open or save files", theme::TEXT_LEGEND) } else { (folder, theme::TEXT) };
            ui.horizontal(|ui| {
                *choose |= ui.button("Choose\u{2026}").clicked();
                if !folder.is_empty() && ui.button("Clear").clicked() {
                    out = Some(json!(""));
                }
                ui.add(egui::Label::new(RichText::new(text).size(theme::SMALL).color(ink)).truncate());
            });
        }
        Kind::Choice(options) => {
            ui.horizontal(|ui| {
                ui.label(bold(s.label));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    for (v, label) in options.iter().rev() {
                        if radio(ui, true, value == json!(v), RichText::new(*label)).clicked() {
                            out = Some(json!(v));
                        }
                    }
                });
            });
        }
        Kind::Number { min, max, .. } => {
            ui.horizontal(|ui| {
                ui.label(bold(s.label));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let id = egui::Id::unique(("setting", s.key));
                    // what is typed is kept apart from the value, so a half-typed "0." stays; only a good one is taken
                    let draft: Option<String> = ui.data(|d| d.get_temp(id));
                    let mut text = draft.unwrap_or_else(|| value.to_string());
                    let good = |t: &str| t.trim().parse::<f64>().ok().filter(|&n| valid(s.kind, n));
                    let ok = good(&text).is_some();
                    let side = if ok { format!("default {}", Settings::default().get(s.key)) } else { format!("{min} to {max}") };
                    let ink = if ok { theme::TEXT_LEGEND } else { theme::ERROR };
                    ui.allocate_ui_with_layout(vec2(70.0, 20.0), Layout::left_to_right(Align::Center), |ui| {
                        ui.set_min_width(70.0);
                        ui.label(RichText::new(side).size(theme::SMALL).color(ink));
                    });
                    ui.visuals_mut().widgets.inactive.bg_stroke.color = theme::BORDER;
                    if !ok {
                        ui.visuals_mut().selection.stroke.color = theme::ERROR;
                        ui.visuals_mut().widgets.inactive.bg_stroke.color = theme::ERROR;
                        ui.visuals_mut().widgets.hovered.bg_stroke.color = theme::ERROR;
                    }
                    let r = ui.add(TextEdit::singleline(&mut text).desired_width(62.0));
                    name(ui, &r, s.label);
                    if r.changed() {
                        ui.data_mut(|d| d.insert_temp(id, text.clone()));
                        if let Some(n) = good(&text) {
                            out = Some(if n.fract() == 0.0 { json!(n as i64) } else { json!(n) });
                        }
                    }
                    if r.lost_focus() {
                        ui.data_mut(|d| d.remove::<String>(id));
                    }
                });
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bad_value_is_its_default_and_the_good_ones_stay() {
        let s = Settings::parse(&json!({
            "colourTolerance": 300, "floodFillThreshold": 12.5, "gridRemovalTolerance": 80, "labelConfidence": 0.65,
            "decimalComma": "yes", "exportFullPrecision": true, "agentStartMode": "whenever", "nonsense": 1
        }));
        let d = Settings::default();
        assert_eq!((s.color_tolerance, s.flood_fill_threshold, s.decimal_comma, s.agent_start_mode.clone()), (60.0, 40.0, false, d.agent_start_mode.clone()));
        assert_eq!((s.grid_removal_tolerance, s.label_confidence, s.export_full_precision), (80.0, 0.65, true));
        for junk in [Value::Null, json!([1]), json!("x")] {
            assert_eq!(Settings::parse(&junk), d);
        }
    }

    #[test]
    fn every_setting_goes_to_the_file_and_back() {
        let mut s = Settings::default();
        for spec in &SPECS {
            let other = match spec.kind {
                Kind::Switch => json!(s.get(spec.key) != json!(true)),
                Kind::Folder => json!("/home/x/figures"),
                Kind::Choice(o) => json!(o[1].0),
                Kind::Number { max, .. } => json!(max),
            };
            assert!(s.set(spec.key, &other), "{}", spec.key);
            assert_ne!(s.get(spec.key), Settings::default().get(spec.key), "{}", spec.key);
        }
        assert_eq!(Settings::parse(&s.to_json()), s);
        assert_eq!(Settings::default().to_json()["colourTolerance"].to_string(), "60");
    }

    #[test]
    fn calibrating_alone_starts_agents_in_automatic_once() {
        let mut s = Settings::default();
        s.change("agentMayCalibrate", &json!(true));
        assert_eq!(s.agent_start_mode, "automatic");
        s.change("agentStartMode", &json!("rounds"));
        s.change("agentMayCalibrate", &json!(true));
        assert_eq!(s.agent_start_mode, "rounds");
    }

    #[test]
    fn what_was_stored_is_there_next_time() {
        let dir = std::env::temp_dir().join(format!("plottracer-settings-{}", std::process::id()));
        let mut a = PlotTracerApp::default();
        a.use_config_dir(dir.clone());
        assert_eq!(a.settings.now, Settings::default());
        a.change_setting("gridRemovalTolerance", &json!(77));
        assert_eq!(a.w.grid_removal.tolerance, 77.0);
        let mut b = PlotTracerApp::default();
        b.use_config_dir(dir.clone());
        assert_eq!((b.settings.now.grid_removal_tolerance, b.w.grid_removal.tolerance), (77.0, 77.0));
        std::fs::write(dir.join(FILE), "{ broken").unwrap();
        let mut c = PlotTracerApp::default();
        c.use_config_dir(dir.clone());
        assert_eq!(c.settings.now, Settings::default());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
