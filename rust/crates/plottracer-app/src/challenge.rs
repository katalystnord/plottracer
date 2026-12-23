//! The Trace Challenge (`games/useTraceChallenge.ts`, `challengeExamples.ts`, `ChallengeOverlay.tsx`,
//! `Fireworks.tsx`, `challengeScores.ts`): four calibrated figures traced by hand against the clock, every error
//! costing time. The rules (the draw, the scoring, what is revealed) are the engine's.

use crate::app::PlotTracerApp;
use crate::icons::Icon;
use crate::overlays::{LineMark, Mark, Overlay, Radius};
use crate::settings::{read_own, write_own};
use crate::theme;
use crate::widgets::name;
use crate::workspace::{AfterDiscard, Confirm, Workspace};
use egui::{pos2, vec2, Align, Align2, Color32, CornerRadius, Layout, Margin, Pos2, Rect, RichText, Shadow, Stroke, TextEdit, Ui, Vec2};
use plottracer_core::algorithms::challenge_score::RoundScore;
use plottracer_core::model::export_precision::DataMappableAxes;
use plottracer_engine::calibration_session::{CalibrationInputs, Placed};
use plottracer_engine::canvas_overlays::PlacedCalibPoint;
use plottracer_engine::tool_mode::ToolMode;
use plottracer_engine::trace_challenge::{
    calibration_inputs_from_anchors, challenge_reveal_for, draw_graded_rounds, score_completed_round, seeded_rng, AnchorEntry, ChallengeAnchor,
    ChallengeCalibration, ChallengeFamily, ChallengeGrade, ChallengePieSlice, ChallengeReveal, ChallengeTruth, ChallengeTruthAxis, ChallengeTruthSeries,
    ChallengeTupleRow, RoundReads, TruthField, DEFAULT_GRADE_PLAN,
};
use serde_json::{json, Value};
use std::path::PathBuf;
use web_time::Instant;

// ---------------------------------------------------------------- the rounds

struct Round {
    /// The bundled example it is played on.
    id: &'static str,
    family: ChallengeFamily,
    grade: ChallengeGrade,
    instruction: &'static str,
    truth: &'static str,
    /// Only the first series is asked for and scored; the figure still shows them all.
    first_only: bool,
}

macro_rules! round {
    ($id:literal, $family:ident, $grade:ident, $first:literal, $truth:literal, $instruction:literal) => {
        Round {
            id: $id,
            family: ChallengeFamily::$family,
            grade: ChallengeGrade::$grade,
            instruction: $instruction,
            truth: include_str!(concat!("../../../../samples/", $truth, ".truth.json")),
            first_only: $first,
        }
    };
}

const CONTROL_BARS: &str = "Trace just the Control bars - the dark blue ones. Drag each from its top corner down to the baseline, left to right.";

static POOL: [Round; 13] = [
    round!("xy", Curve, Hard, false, "xy-stress-strain", "Trace the stress-strain curve - place points along it, left to right."),
    round!("xy-multi", Curve, Easy, true, "xy-multiseries-modulus", "Trace just the top curve - Blend A (the highest line)."),
    round!("dashed", Curve, Hard, true, "xy-dashed-release", "Trace just Formulation A - the solid curve (the highest one)."),
    round!("scatter", Scatter, Medium, false, "scatter-crosslink-modulus", "Place one point on each marker in the scatter."),
    round!("histogram", Histogram, Medium, false, "histogram-pore-size", "Trace the histogram - click the two top corners of each bar (bin start, then bin end)."),
    round!("bar", Bar, Easy, false, "bar-tensile-strength", "Trace the bar chart - drag each bar from its top corner down to the baseline, left to right."),
    round!(
        "boxplot",
        Box,
        Hard,
        false,
        "bar-box-plot-tensile-strength",
        "Trace each box - place Whisker Lo, Q1, Median, Q3, Whisker Hi per box (the tips bar shows what\u{2019}s next)."
    ),
    Round {
        id: "bar-grouped",
        family: ChallengeFamily::Bar,
        grade: ChallengeGrade::Easy,
        instruction: CONTROL_BARS,
        truth: include_str!("../../../../samples/bar-grouped-viability.truth.json"),
        first_only: true,
    },
    // whether the player notices that Control has no Lactose bar is what this round asks, so it is not said
    Round {
        id: "bar-grouped-missing",
        family: ChallengeFamily::Bar,
        grade: ChallengeGrade::Easy,
        instruction: CONTROL_BARS,
        truth: include_str!("../../../../samples/bar-grouped-missing-assay.truth.json"),
        first_only: true,
    },
    round!(
        "bar-stacked",
        Bar,
        Easy,
        true,
        "bar-stacked-cost",
        "Trace just the bottom segment of each bar - Materials. Drag each from the top of that segment down to the baseline."
    ),
    round!("spider", Spider, Easy, true, "spider-material-profile", "Place one point on each axis of the Chitosan film profile - see the legend for its colour."),
    round!(
        "pie",
        Pie,
        Medium,
        false,
        "pie-filler-composition",
        "Click each slice boundary on the rim - start at the top (12 o\u{2019}clock) and work clockwise."
    ),
    round!("pie-exploded", Pie, Hard, false, "pie-exploded-market-share", "Click each slice boundary - start at the top (12 o\u{2019}clock) and work clockwise."),
];

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}

fn anchor(v: &Value) -> ChallengeAnchor {
    ChallengeAnchor { px: num(&v["px"]), py: num(&v["py"]), value: v["value"].as_f64(), name: v["name"].as_str().map(str::to_string) }
}

fn truth_axis(v: &Value) -> ChallengeTruthAxis {
    ChallengeTruthAxis { label: v["label"].as_str().unwrap_or("").to_string(), min: num(&v["min"]), max: num(&v["max"]) }
}

fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

/// A figure's committed truth, in the game's form. A spider's file has one scale per spoke and names its spokes one by
/// one, where the calibration has one repeating step; a pie's gives its fitted center and rim, which are not placed.
fn truth_of(text: &str, first_only: bool) -> ChallengeTruth {
    let v: Value = serde_json::from_str(text).unwrap_or_default();
    let c = &v["calibration"];
    let spokes = v["axes"].as_array();
    let named = |k: &str| (k.to_string(), AnchorEntry::One(anchor(&c["anchors"][k])));
    let anchors = if let Some(spokes) = spokes {
        let all = (1..=spokes.len()).map(|i| anchor(&c["anchors"][format!("spoke{i}")])).collect();
        vec![named("origin"), ("spoke".to_string(), AnchorEntry::Many(all))]
    } else if v["graphType"] == "pie" {
        vec![("outline".to_string(), AnchorEntry::Many(list(&c["anchors"]["outline"]).iter().map(anchor).collect()))]
    } else {
        c["anchors"].as_object().map(|a| a.keys().map(|k| named(k)).collect()).unwrap_or_default()
    };
    let at = |p: &Value| (num(&p["px"]), num(&p["py"]));
    let point = |p: &Value| {
        let field = |(k, f): (&String, &Value)| (k.clone(), f.as_str().map_or_else(|| TruthField::Num(num(f)), |s| TruthField::Str(s.to_string())));
        p.as_object().map(|o| o.iter().map(field).collect()).unwrap_or_default()
    };
    ChallengeTruth {
        graph_type: v["graphType"].as_str().unwrap_or("").to_string(),
        axes: v["axes"].as_object().map(|a| (a.get("x").map(truth_axis), truth_axis(&v["axes"]["y"]))),
        spokes: spokes.map(|s| s.iter().map(|k| (num(&k["centre"]), num(&k["max"]))).collect()),
        total: v["total"].as_f64(),
        calibration: ChallengeCalibration {
            image_width: num(&c["imageWidth"]),
            image_height: num(&c["imageHeight"]),
            anchors,
            slices: c["slices"].as_array().map(|s| s.iter().map(|sl| ChallengePieSlice { apex: at(&sl["apex"]), start_edge: at(&sl["startEdge"]), end_edge: at(&sl["endEdge"]) }).collect()),
        },
        series: list(&v["series"])
            .iter()
            .take(if first_only { 1 } else { usize::MAX })
            .map(|s| ChallengeTruthSeries { name: s["name"].as_str().unwrap_or("").to_string(), points: list(&s["points"]).iter().map(point).collect() })
            .collect(),
    }
}

// ---------------------------------------------------------------- the best times

#[derive(Debug, Clone, PartialEq)]
pub struct HighScore {
    pub name: String,
    pub date: String,
    pub seconds: f64,
}

const MAX_HIGH_SCORES: usize = 10;
const SCORES_FILE: &str = "challenge-scores.json";
const SEED_FILE: &str = "challenge-seed.json";

fn ranked(mut board: Vec<HighScore>) -> Vec<HighScore> {
    board.sort_by(|a, b| a.seconds.total_cmp(&b.seconds));
    board.truncate(MAX_HIGH_SCORES);
    board
}

/// The board as stored; what is no score in it is left out.
fn board_from(v: &Value) -> Vec<HighScore> {
    let one = |h: &Value| Some(HighScore { name: h["name"].as_str()?.to_string(), date: h["date"].as_str().unwrap_or("").to_string(), seconds: h["adjustedSeconds"].as_f64()? });
    ranked(list(v).iter().filter_map(one).collect())
}

fn board_json(board: &[HighScore]) -> Value {
    board.iter().map(|h| json!({ "name": h.name, "date": h.date, "adjustedSeconds": h.seconds })).collect()
}

fn qualifies(seconds: f64, board: &[HighScore]) -> bool {
    board.len() < MAX_HIGH_SCORES || board.last().is_some_and(|h| seconds < h.seconds)
}

fn today() -> String {
    crate::clock::iso_now()[..10].to_string()
}

// ---------------------------------------------------------------- the game

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Intro,
    Playing,
    Reveal,
    Results,
}

#[derive(Default)]
pub struct Challenge {
    /// None: no game is on.
    pub phase: Option<Phase>,
    queue: Vec<usize>,
    round: usize,
    started: Option<Instant>,
    pub scores: Vec<RoundScore>,
    pub board: Vec<HighScore>,
    /// The true answer drawn on the figure once a round is done.
    pub reveal: Option<ChallengeReveal>,
    player: String,
    saved: bool,
    fireworks: Fireworks,
    /// Where the best times are kept, and a seed that makes a game replayable; None keeps nothing.
    pub dir: Option<PathBuf>,
}

impl Challenge {
    /// A round is being traced: by hand, so the automatic tools are greyed (`data_extraction_tools_for`'s `by_hand`).
    pub fn by_hand(&self) -> bool {
        self.phase == Some(Phase::Playing)
    }

    fn total(&self) -> f64 {
        self.scores.iter().map(|s| s.adjusted_seconds).sum()
    }

    fn at(&self) -> Option<&'static Round> {
        self.queue.get(self.round).and_then(|&i| POOL.get(i))
    }

    /// The rounds of this game, as their examples' ids.
    pub fn rounds(&self) -> Vec<&'static str> {
        self.queue.iter().filter_map(|&i| POOL.get(i)).map(|r| r.id).collect()
    }
}

impl Workspace {
    /// Take the challenge, asking first when that would lose unsaved work.
    pub fn request_challenge(&mut self) {
        if self.is_dirty() {
            self.confirm = Some(Confirm::Discard(Box::new(AfterDiscard::StartChallenge)));
        } else {
            self.start_challenge();
        }
    }

    pub fn start_challenge(&mut self) {
        let stored = |file| self.challenge.dir.as_deref().and_then(|d| read_own(d, file));
        let board = stored(SCORES_FILE).map(|v| board_from(&v)).unwrap_or_default();
        let seed = stored(SEED_FILE).and_then(|v| v.as_f64()).unwrap_or_else(|| {
            let since = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).unwrap_or_default();
            f64::from(since.subsec_nanos()) + since.as_secs() as f64 % 1e6
        });
        let queue = draw_graded_rounds(POOL.len(), |i| POOL[i].grade, &DEFAULT_GRADE_PLAN, &mut seeded_rng(seed));
        let dir = self.challenge.dir.take();
        self.challenge = Challenge { phase: Some(Phase::Intro), queue, board, dir, ..Default::default() };
    }

    pub fn begin_challenge(&mut self) {
        self.challenge.scores.clear();
        self.challenge.round = 0;
        self.load_round();
    }

    /// Put the round's figure up, calibrated from its committed anchors and captured; the clock starts last.
    fn load_round(&mut self) {
        self.challenge.started = None;
        self.challenge.reveal = None;
        self.challenge.phase = Some(Phase::Playing);
        let Some(round) = self.challenge.at() else { return };
        self.open_example(round.id);
        let inputs = calibration_inputs_from_anchors(&truth_of(round.truth, round.first_only).calibration);
        // a repeating step has its copies first: without them a spider keeps only its first spokes
        while self.session.get_repeat_count() < inputs.repeat_count && self.session.add_repeat() {}
        let placed = inputs.placed.into_iter().map(|(k, a)| (k, PlacedCalibPoint { px: a.px, py: a.py, values: a.values })).collect();
        let calibrated = self.session.adopt_calibration(&CalibrationInputs { placed: Placed(placed), option_values: Default::default(), global_values: Default::default() });
        // a figure that would not calibrate shows its card, which says why
        self.calib_expanded = !calibrated;
        self.figure_captured = true;
        self.mode = ToolMode::PlacePoint;
        self.restart_history();
        self.challenge.started = Some(Instant::now());
    }

    fn round_reads(&self) -> RoundReads {
        let s = &self.session;
        RoundReads {
            datasets: s.get_all_datasets_data().into_iter().map(|d| d.points.into_iter().map(|p| p.data).collect()).collect(),
            histogram_bins: s.get_histogram_bins().into_iter().map(|b| b.map(|b| (b.bin_start, b.bin_end, b.value))).collect(),
            spider_values: s.get_spider_table().columns.into_iter().next().map(|c| c.values),
            tuple_rows: s
                .get_tuple_rows(None)
                .into_iter()
                .map(|r| ChallengeTupleRow { points: r.points.into_iter().map(|p| p.map(|p| (p.px, p.data))).collect(), derived: r.derived })
                .collect(),
        }
    }

    pub fn finish_round(&mut self) {
        let (Some(round), Some(started)) = (self.challenge.at(), self.challenge.started) else { return };
        let truth = truth_of(round.truth, round.first_only);
        let score = score_completed_round(&self.round_reads(), round.family, &truth, started.elapsed().as_secs_f64());
        self.challenge.scores.push(score);
        self.challenge.reveal = {
            let axes = self.session.get_axes();
            let place = |x: f64, y: f64| axes.map_or((f64::NAN, f64::NAN), |a| a.data_to_pixel(x, y));
            let place: &dyn Fn(f64, f64) -> (f64, f64) = &place;
            challenge_reveal_for(round.family, &truth, axes.is_some().then_some(place))
        };
        self.challenge.phase = Some(Phase::Reveal);
    }

    pub fn next_round(&mut self) {
        if self.challenge.round + 1 < self.challenge.queue.len() {
            self.challenge.round += 1;
            self.load_round();
        } else {
            self.challenge.reveal = None;
            self.challenge.phase = Some(Phase::Results);
        }
    }

    pub fn save_high_score(&mut self) {
        let typed = self.challenge.player.trim();
        let name = if typed.is_empty() { "Anonymous".to_string() } else { typed.to_string() };
        let mut board = std::mem::take(&mut self.challenge.board);
        board.push(HighScore { name, date: today(), seconds: self.challenge.total() });
        self.challenge.board = ranked(board);
        self.challenge.saved = true;
        write_own(self.challenge.dir.as_deref(), SCORES_FILE, &board_json(&self.challenge.board));
    }

    /// Leave the game, finished or not: back to how the app opens.
    pub fn end_challenge(&mut self) {
        let dir = self.challenge.dir.take();
        self.challenge = Challenge { dir, ..Default::default() };
        self.close_document();
    }
}

const TRUTH: Color32 = Color32::from_rgb(0x2e, 0x9e, 0x5b);

/// The round's true answer over the figure.
pub fn reveal_layer(w: &Workspace, o: &mut Overlay) {
    let Some(r) = &w.challenge.reveal else { return };
    for c in &r.curves {
        o.push(Mark::Line(LineMark::new(c.clone()).color(TRUTH).width(2.0).dash(8.0, 5.0)));
    }
    for &at in &r.markers {
        o.push(Mark::Circle { at, radius: Radius::Screen(6.0), stroke: Stroke::new(2.0, TRUTH), dashed: false, fill: None });
    }
}

// ---------------------------------------------------------------- the screens

fn clock(seconds: f64) -> String {
    let s = seconds as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

fn secs(s: f64) -> String {
    format!("{s:.1}s")
}

fn primary(ui: &mut Ui, label: &str) -> bool {
    let text = RichText::new(label).font(theme::bold(theme::REGULAR)).color(Color32::WHITE);
    ui.add(egui::Button::new(text).fill(theme::PRIMARY).stroke(Stroke::NONE).corner_radius(theme::RADIUS).min_size(vec2(0.0, 30.0))).clicked()
}

fn frame(round: u8, blur: u8, dark: u8) -> egui::Frame {
    egui::Frame::new()
        .fill(theme::BG_PRIMARY)
        .stroke(theme::line(theme::BORDER))
        .corner_radius(CornerRadius::same(round))
        .shadow(Shadow { offset: [0, 6], blur, spread: 0, color: Color32::from_black_alpha(dark) })
}

fn row(ui: &mut Ui, left: RichText, right: RichText) {
    ui.horizontal(|ui| {
        ui.label(left);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(right));
    });
}

impl PlotTracerApp {
    pub(crate) fn challenge_screens(&mut self, ctx: &egui::Context) {
        match self.w.challenge.phase {
            None => {}
            Some(Phase::Intro) => self.intro(ctx),
            Some(Phase::Playing) => self.round_strip(ctx),
            Some(Phase::Reveal) => self.round_result(ctx),
            Some(Phase::Results) => self.results(ctx),
        }
    }

    fn intro(&mut self, ctx: &egui::Context) {
        let count = self.w.challenge.queue.len();
        let mut answer = None;
        egui::Modal::new(egui::Id::unique("challenge")).frame(frame(10, 32, 77).inner_margin(20)).backdrop_color(Color32::from_black_alpha(89)).show(ctx, |ui| {
            ui.set_width(400.0);
            ui.horizontal(|ui| {
                ui.add(self.icons.image(ui.ctx(), Icon::Target, 20.0));
                ui.label(RichText::new("The Trace Challenge").font(theme::bold(20.0)));
            });
            ui.add_space(8.0);
            let p = |ui: &mut Ui, text: &str, ink: Color32| {
                ui.label(crate::help::runs(text, theme::REGULAR, ink, ink));
                ui.add_space(5.0);
            };
            p(ui, &format!("You'll get **{count}** figures, each already calibrated. For each one, read the instruction, **trace it by placing points**, then hit **Done**."), theme::TEXT);
            p(ui, "You're racing the clock - and every error adds time. Miss a point, place it sloppily, or leave a curve half-traced and seconds pile on. **Lowest total time wins.**", theme::TEXT);
            p(ui, "Every figure is traced **by hand**, with Place points: the automatic tools are greyed for the round. It is a test of your eye and your aim. Ready?", theme::TEXT_LEGEND);
            ui.add_space(6.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary(ui, "Start the challenge") {
                    answer = Some(true);
                }
                if ui.add(crate::widgets::quiet(egui::Button::new("Cancel")).min_size(vec2(0.0, 30.0))).clicked() {
                    answer = Some(false);
                }
            });
        });
        match answer {
            Some(true) => self.w.begin_challenge(),
            // nothing has been opened yet: the figure in hand stays
            Some(false) => self.w.challenge = Challenge { dir: self.w.challenge.dir.take(), ..Default::default() },
            None => {}
        }
    }

    fn round_strip(&mut self, ctx: &egui::Context) {
        let c = &self.w.challenge;
        let elapsed = c.started.map_or(0.0, |s| s.elapsed().as_secs_f64());
        let (round, count, instruction) = (c.round + 1, c.queue.len(), c.at().map_or("", |r| r.instruction));
        let screen = ctx.content_rect();
        let (mut done, mut quit) = (false, false);
        egui::Area::new(egui::Id::unique("challenge-strip")).order(egui::Order::Foreground).pivot(Align2::CENTER_TOP).fixed_pos(pos2(screen.center().x, screen.top() + 60.0)).show(ctx, |ui| {
            frame(23, 16, 46).inner_margin(Margin::symmetric(14, 8)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    ui.label(RichText::new(format!("Round {round}/{count}")).font(theme::bold(theme::REGULAR)));
                    ui.label(RichText::new(format!("\u{23f1} {}", clock(elapsed))).font(theme::bold(theme::REGULAR)).color(theme::PRIMARY));
                    let g = ui.painter().layout_no_wrap(instruction.to_string(), theme::font(theme::REGULAR), theme::TEXT_SECONDARY);
                    let room = (screen.width() * 0.86 - 330.0).max(120.0);
                    ui.scope(|ui| {
                        ui.set_max_width(g.size().x.min(room) + 1.0);
                        ui.add(egui::Label::new(RichText::new(instruction).color(theme::TEXT_SECONDARY)).truncate());
                    });
                    done = primary(ui, "Done");
                    let x = ui.add(egui::Button::new(RichText::new("\u{2715}").size(16.0).color(theme::TEXT_LEGEND)).frame(false));
                    name(ui, &x, "Quit the challenge");
                    quit = x.on_hover_text("Quit the challenge and return to the workspace").clicked();
                });
            });
        });
        ctx.request_repaint_after(std::time::Duration::from_millis(200));
        if done {
            self.w.finish_round();
        } else if quit {
            self.w.end_challenge();
        }
    }

    fn round_result(&mut self, ctx: &egui::Context) {
        let c = &self.w.challenge;
        let last = c.round + 1 >= c.queue.len();
        let score = c.scores.last().copied();
        let screen = ctx.content_rect();
        let mut next = false;
        egui::Area::new(egui::Id::unique("challenge-result")).order(egui::Order::Foreground).pivot(Align2::CENTER_BOTTOM).fixed_pos(pos2(screen.center().x, screen.bottom() - 44.0)).show(ctx, |ui| {
            frame(10, 24, 56).inner_margin(16).show(ui, |ui| {
                ui.set_width(286.0);
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.label(RichText::new("The true answer is shown on the figure.").size(theme::SMALL).color(theme::TEXT_LEGEND));
                if let Some(s) = score {
                    row(ui, RichText::new("Round time").font(theme::bold(theme::REGULAR)), RichText::new(secs(s.adjusted_seconds)).font(theme::bold(22.0)));
                    ui.add_space(4.0);
                    let b = &s.breakdown;
                    let small = |t: String| RichText::new(t).size(theme::SMALL).color(theme::TEXT_SECONDARY);
                    row(ui, small("Traced in".into()), small(secs(s.raw_seconds)));
                    for (label, seconds) in [
                        ("Position error".to_string(), b.error_seconds),
                        ("Under-traced".to_string(), b.coverage_seconds),
                        (format!("Missed ({})", b.misses), b.miss_seconds),
                        (format!("Extra ({})", b.extras), b.extra_seconds),
                    ] {
                        if seconds > 0.001 {
                            row(ui, small(label), small(format!("+{}", secs(seconds))));
                        }
                    }
                }
                ui.add_space(10.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| next = primary(ui, if last { "See results \u{2192}" } else { "Next round \u{2192}" }));
            });
        });
        if next {
            self.w.next_round();
        }
    }

    fn results(&mut self, ctx: &egui::Context) {
        let c = &mut self.w.challenge;
        let (total, count) = (c.total(), c.queue.len());
        let enter = !c.saved && qualifies(total, &c.board);
        let (mut save, mut finish) = (false, false);
        let shown = egui::Modal::new(egui::Id::unique("challenge")).frame(frame(10, 32, 77).inner_margin(20)).backdrop_color(Color32::from_black_alpha(89)).show(ctx, |ui| {
            ui.set_width(400.0);
            ui.label(RichText::new("\u{1f3c1} Challenge complete").font(theme::bold(20.0)));
            ui.add_space(12.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(format!("Total adjusted time \u{b7} {count} rounds")).size(theme::SMALL).color(theme::TEXT_LEGEND));
                ui.label(RichText::new(secs(total)).font(theme::bold(40.0)));
            });
            ui.add_space(12.0);
            if enter {
                egui::Frame::new().fill(theme::BG_CANVAS).corner_radius(CornerRadius::same(8)).inner_margin(12).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("\u{1f389} High score! Enter your name:").font(theme::bold(theme::REGULAR)));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            save = primary(ui, "Save");
                            let r = ui.add(TextEdit::singleline(&mut c.player).char_limit(24).hint_text("Your name").desired_width(ui.available_width()));
                            name(ui, &r, "Your name");
                            if !ui.data(|d| d.get_temp::<bool>(r.id).unwrap_or(false)) {
                                r.request_focus();
                                ui.data_mut(|d| d.insert_temp(r.id, true));
                            }
                        });
                    });
                });
                ui.add_space(8.0);
            }
            ui.label(RichText::new("BEST TIMES").font(theme::bold(theme::SMALL)).color(theme::TEXT_LEGEND));
            if c.board.is_empty() {
                ui.label(RichText::new("No scores yet - you're first!").color(theme::TEXT_LEGEND));
            }
            ui.spacing_mut().item_spacing.y = 0.0;
            for (i, h) in c.board.iter().enumerate() {
                let fill = if i % 2 == 0 { theme::BG_CANVAS } else { Color32::TRANSPARENT };
                egui::Frame::new().fill(fill).corner_radius(CornerRadius::same(4)).inner_margin(Margin::symmetric(6, 4)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{}.", i + 1)).color(theme::TEXT_LEGEND));
                        ui.label(RichText::new(&h.name).font(theme::bold(theme::REGULAR)));
                        ui.label(RichText::new(&h.date).color(theme::TEXT_LEGEND));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(RichText::new(secs(h.seconds)).font(theme::bold(theme::REGULAR))));
                    });
                });
            }
            ui.add_space(16.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| finish = primary(ui, "Finish"));
        });
        let card = shown.response.rect;
        c.fireworks.draw(ctx, card, &ctx.layer_painter(shown.response.layer_id).with_clip_rect(card));
        if save {
            self.w.save_high_score();
        }
        if finish {
            self.w.end_challenge();
        }
    }
}

// ---------------------------------------------------------------- the fireworks

const SPARKS: [&str; 6] = ["#e8912d", "#5fb4e0", "#7fcf7f", "#d8412f", "#a07de0", "#f2c94c"];

struct Spark {
    at: Pos2,
    speed: Vec2,
    life: f32,
    color: Color32,
}

/// Bursts for four seconds. It moves by time, not by frame, so it looks the same on every screen.
#[derive(Default)]
struct Fireworks {
    age: f32,
    next_burst: f32,
    sparks: Vec<Spark>,
    seed: u32,
}

impl Fireworks {
    fn chance(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.seed >> 8) as f32 / (1 << 24) as f32
    }

    fn step(&mut self, dt: f32, size: Vec2) {
        self.age += dt;
        if self.age < 4.0 && self.age >= self.next_burst {
            self.next_burst = self.age + 0.48;
            let at = pos2(size.x * (0.2 + self.chance() * 0.6), size.y * (0.2 + self.chance() * 0.4));
            let color = theme::hex(SPARKS[(self.chance() * SPARKS.len() as f32) as usize % SPARKS.len()]);
            let n = 26 + (self.chance() * 18.0) as usize;
            for i in 0..n {
                let angle = std::f32::consts::TAU * i as f32 / n as f32 + self.chance() * 0.2;
                let speed = 1.5 + self.chance() * 3.5;
                self.sparks.push(Spark { at, speed: Vec2::angled(angle) * speed, life: 1.0, color });
            }
        }
        // the web app's step is one frame of a 60 Hz screen
        let frames = dt * 60.0;
        for s in &mut self.sparks {
            s.at += s.speed * frames;
            s.speed.y += 0.04 * frames;
            s.speed.x *= 0.99f32.powf(frames);
            s.life -= 0.012 * frames;
        }
        self.sparks.retain(|s| s.life > 0.0);
    }

    fn draw(&mut self, ctx: &egui::Context, card: Rect, painter: &egui::Painter) {
        if self.age >= 4.0 && self.sparks.is_empty() {
            return;
        }
        self.step(ctx.input(|i| i.stable_dt).min(0.1), card.size());
        for s in &self.sparks {
            painter.circle_filled(card.min + s.at.to_vec2(), 2.4, s.color.gamma_multiply(s.life));
        }
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::examples::example;

    fn play(id: &str) -> Workspace {
        let mut w = Workspace::default();
        w.challenge.queue = vec![POOL.iter().position(|r| r.id == id).unwrap()];
        w.begin_challenge();
        w
    }

    #[test]
    fn every_round_opens_calibrated_and_ready_to_trace() {
        for r in &POOL {
            let w = play(r.id);
            assert!(w.session.is_calibrated(), "{}: {:?}", r.id, w.session.get_calibration_error());
            assert_eq!(w.mode, ToolMode::PlacePoint);
            assert!(w.figure_captured && !w.calib_expanded && w.challenge.by_hand() && !w.is_dirty());
            let e = example(r.id).unwrap();
            assert_eq!(w.session.get_config().id, e.axes);
        }
    }

    #[test]
    fn every_round_reveals_its_answer_on_the_figure() {
        for r in &POOL {
            let mut w = play(r.id);
            w.finish_round();
            let img = w.image.clone().unwrap();
            let shown = w.challenge.reveal.clone().unwrap();
            let all: Vec<_> = shown.curves.concat().into_iter().chain(shown.markers).collect();
            assert!(all.len() > 1, "{}", r.id);
            assert!(all.iter().all(|p| p.0 >= 0.0 && p.0 <= img.width as f64 && p.1 >= 0.0 && p.1 <= img.height as f64), "{}", r.id);
            assert!(w.challenge.scores[0].breakdown.misses > 0 || w.challenge.scores[0].penalty_seconds > 0.0, "{}: nothing traced costs time", r.id);
        }
    }

    /// Placing each true point where the reveal shows it costs next to nothing.
    #[test]
    fn a_perfect_trace_adds_no_time() {
        for id in ["xy", "xy-multi", "dashed", "scatter", "spider"] {
            let mut w = play(id);
            w.finish_round();
            let r = w.challenge.reveal.clone().unwrap();
            let truth: Vec<_> = if id == "spider" { r.markers } else { r.curves.concat().into_iter().chain(r.markers).collect() };
            let mut w = play(id);
            for (x, y) in truth {
                w.canvas_click(x, y);
            }
            w.finish_round();
            let s = w.challenge.scores[0];
            assert!(s.penalty_seconds < 0.5, "{id}: {s:?}");
        }
    }

    #[test]
    fn a_game_is_two_easy_one_medium_and_one_hard_and_a_seed_replays_it() {
        let dir = std::env::temp_dir().join(format!("plottracer-challenge-{}", std::process::id()));
        write_own(Some(&dir), SEED_FILE, &json!(7));
        let mut w = Workspace::default();
        w.challenge.dir = Some(dir.clone());
        w.start_challenge();
        let first = w.challenge.rounds();
        let grade = |g| w.challenge.queue.iter().filter(|&&i| POOL[i].grade == g).count();
        assert_eq!((grade(ChallengeGrade::Easy), grade(ChallengeGrade::Medium), grade(ChallengeGrade::Hard)), (2, 1, 1));
        w.start_challenge();
        assert_eq!(w.challenge.rounds(), first);

        // the best times are kept
        w.challenge.player = "  ".into();
        w.save_high_score();
        w.end_challenge();
        assert!(w.image.is_none() && w.challenge.phase.is_none() && w.config_id == "xy");
        w.start_challenge();
        assert_eq!(w.challenge.board.len(), 1);
        assert_eq!((w.challenge.board[0].name.as_str(), w.challenge.board[0].date.as_str()), ("Anonymous", &crate::clock::iso_now()[..10]));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_board_keeps_the_ten_fastest_and_skips_what_is_no_score() {
        let raw: Value = (0..12).map(|i| json!({ "name": "a", "date": "2026-01-01", "adjustedSeconds": 12 - i })).chain([json!({ "name": 3 }), Value::Null]).collect();
        let b = board_from(&raw);
        assert_eq!((b.len(), b[0].seconds, b[9].seconds), (10, 1.0, 10.0));
        assert!(qualifies(9.0, &b) && !qualifies(10.0, &b) && qualifies(1e9, &b[..3]));
        assert_eq!(board_from(&board_json(&b)), b);
        assert!(board_from(&json!("broken")).is_empty());
    }

    #[test]
    fn the_fireworks_end() {
        let mut f = Fireworks::default();
        f.step(0.016, vec2(400.0, 400.0));
        assert!(!f.sparks.is_empty());
        for _ in 0..400 {
            f.step(0.016, vec2(400.0, 400.0));
        }
        assert!(f.sparks.is_empty());
    }

    #[test]
    fn times_read_as_on_a_clock() {
        assert_eq!((clock(65.9), clock(0.0), secs(12.34)), ("1:05".to_string(), "0:00".to_string(), "12.3s".to_string()));
    }
}
