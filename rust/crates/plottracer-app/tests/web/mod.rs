//! Today's window tests, walked over this window: the same clicks at the same places of the canvas, in a window of the
//! same size (`ui/__tests__/workspace.e2e.test.ts`). Every case is in `WEB_CASES.md`.
#![allow(dead_code)]

use super::driver::*;
use egui::accesskit::Role;
use egui::{pos2, vec2, Key, Modifiers, Pos2};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use plottracer_app::app::PlotTracerApp;
use plottracer_app::tables::{self, Sheet};
use plottracer_engine::data_area::DataArea;
use plottracer_engine::tool_mode::ToolMode;

pub type P = (f32, f32);

impl App {
    /// The web tests' own start: the stress and strain figure, this graph type, captured.
    pub fn web(kind: &str) -> App {
        App::web_over(kind, &repo().join("samples/xy-stress-strain.png"))
    }

    pub fn web_over(kind: &str, file: &std::path::Path) -> App {
        let mut a = App::web_uncaptured(kind, file);
        a.press("Capture figure");
        a.say_yes();
        assert!(a.w().figure_captured);
        a
    }

    /// The window with nothing in it.
    pub fn web_empty() -> App {
        let mut h = Harness::builder().with_size(vec2(1780.0, 1000.0)).with_step_dt(1.0 / 60.0).wgpu_setup(gpu()).build_eframe(|cc| PlotTracerApp::new(cc));
        h.run_steps(3);
        App(h)
    }

    pub fn web_uncaptured(kind: &str, file: &std::path::Path) -> App {
        let mut a = App::web_empty();
        a.0.state_mut().open_path(file);
        a.until("the picture is open", |a| a.w().image.is_some());
        a.0.run_steps(3);
        if kind != "XY" {
            a.pick_type("XY", kind);
        }
        a
    }

    pub fn pick_type(&mut self, now: &str, kind: &str) {
        // the type's button is in the top bar: a card's button may have the same word
        let found = self.0.query_all_by_role_and_label(egui::accesskit::Role::Button, now).map(|n| n.rect().center());
        let at = found.min_by(|a, b| a.y.total_cmp(&b.y)).unwrap_or_else(|| panic!("no button {now:?} on screen"));
        self.press_at(at, 1);
        self.press(kind);
    }

    /// Step until this holds; never a wait of a fixed length.
    pub fn until(&mut self, what: &str, holds: impl Fn(&App) -> bool) {
        for _ in 0..3000 {
            if holds(self) {
                self.0.run_steps(3);
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
            self.0.step();
        }
        panic!("never: {what}");
    }

    /// A place on the canvas, counted from its corner.
    pub fn on(&self, p: P) -> Pos2 {
        self.0.state().canvas_origin() + vec2(p.0, p.1)
    }

    pub fn tap(&mut self, x: f32, y: f32) {
        self.press_at(self.on((x, y)), 1);
    }

    pub fn pull(&mut self, from: P, to: P) {
        self.drag_screen(self.on(from), self.on(to));
    }

    /// Where an image pixel stands on the canvas.
    pub fn of(&self, x: f64, y: f64) -> P {
        let p = self.screen(x, y) - self.0.state().canvas_origin();
        (p.x, p.y)
    }

    /// Type into the step's box in hand, over what is there, and confirm with Enter.
    pub fn say(&mut self, v: &str) {
        if !self.0.ctx.egui_wants_keyboard_input() {
            let s = self.w().session.get_current_step().expect("a step");
            let name = format!("{} {}", s.label, s.value_fields[0].label);
            let at = self.0.get_by_role_and_label(Role::TextInput, &name).rect().center();
            self.press_at(at, 1);
        }
        self.enter(v);
    }

    pub fn key(&mut self, k: Key) {
        self.0.key_press(k);
        self.0.run_steps(3);
    }

    pub fn ctrl(&mut self, k: Key) {
        self.0.key_press_modifiers(Modifiers::COMMAND, k);
        self.0.run_steps(3);
    }

    pub fn count(&self, role: Role, name: &str) -> usize {
        self.0.query_all_by_role_and_label(role, name).count()
    }

    pub fn shows(&self, button: &str) -> bool {
        self.count(Role::Button, button) > 0
    }

    pub fn greyed(&self, button: &str) -> bool {
        let n = self.0.query_all_by_role_and_label(Role::Button, button).next().unwrap_or_else(|| panic!("no button {button:?}"));
        n.accesskit_node().is_disabled()
    }

    pub fn assert_says(&self, words: &str) {
        assert!(self.has(words), "not on screen: {words:?}");
    }

    pub fn assert_silent(&self, words: &str) {
        assert!(!self.has(words), "on screen: {words:?}");
    }

    pub fn mark_area(&mut self, a: P, b: P) {
        self.assert_says("Mark the data area: drag a box from one corner of the plot to the opposite corner");
        self.pull(a, b);
        assert!(self.area().is_some());
    }

    pub fn area(&self) -> Option<DataArea> {
        self.w().session.get_data_area()
    }

    pub fn calibrated(&self) -> bool {
        self.w().session.is_calibrated()
    }

    pub fn mode(&self) -> ToolMode {
        self.w().mode
    }

    pub fn points_tool(&mut self) {
        self.tool("Place points");
    }

    /// Pick a tool of the Data extraction card, opening the card first where it is folded.
    pub fn tool(&mut self, name: &str) {
        if !self.shows(name) {
            self.press("Data extraction");
        }
        self.press(name);
    }

    pub fn calibrate_only(&mut self) {
        self.mark_area((100.0, 100.0), (400.0, 250.0));
        self.tap(100.0, 250.0);
        self.say("0");
        self.tap(400.0, 250.0);
        self.say("10");
        self.say("0"); // Y1: the shared corner, placed already
        self.tap(100.0, 100.0);
        self.say("10");
        self.calibrate();
    }

    /// 0 to 10 on both axes over (100, 250), (400, 100), ending on Place points.
    pub fn calibrate_standard(&mut self) {
        self.calibrate_only();
        self.points_tool();
    }

    /// The first and the last category's ticks, half a category in from each end, and how many there are.
    pub fn category_ticks(&mut self, from: P, to: P, count: usize) {
        let k = if count > 1 { 1.0 / (2 * count) as f32 } else { 0.0 };
        self.tap(from.0 + (to.0 - from.0) * k, from.1 + (to.1 - from.1) * k);
        self.tap(to.0 - (to.0 - from.0) * k, to.1 - (to.1 - from.1) * k);
        self.say(&count.to_string());
    }

    /// 0 to 10 upward from (300, 400) to (300, 100), categories along the bottom.
    pub fn calibrate_bars(&mut self, categories: usize) {
        if self.area().is_none() {
            self.mark_area((100.0, 100.0), (500.0, 400.0));
        }
        self.tap(300.0, 400.0);
        self.say("0");
        self.tap(300.0, 100.0);
        self.say("10");
        self.category_ticks((100.0, 400.0), (500.0, 400.0), categories);
        self.calibrate();
        self.points_tool();
    }

    pub fn sheet(&mut self) -> Sheet {
        tables::build(&mut self.0.state_mut().w).expect("a table")
    }

    pub fn rows(&mut self) -> usize {
        self.sheet().rows
    }

    /// A row of the table as it reads, without its number and what is blank.
    pub fn cells(&mut self, row: usize) -> Vec<String> {
        let s = self.sheet();
        (1..s.columns.len()).map(|c| s.cell(row, c).text.clone()).filter(|t| !t.is_empty()).collect()
    }

    /// The whole table, row by row.
    pub fn text(&mut self) -> String {
        let s = self.sheet();
        (0..s.rows).map(|r| (0..s.columns.len()).map(|c| s.cell(r, c).text.clone()).collect::<Vec<_>>().join("|")).collect::<Vec<_>>().join("\n")
    }

    pub fn heads(&mut self) -> Vec<String> {
        self.sheet().heads.iter().flatten().map(|h| h.text.clone()).collect()
    }

    pub fn row(&mut self, row: usize) -> Vec<f64> {
        self.cells(row).iter().map(|c| c.trim_matches(['[', ']']).parse().unwrap_or(f64::NAN)).collect()
    }

    pub fn assert_row(&mut self, row: usize, want: &[f64]) {
        let got = self.row(row);
        assert!(got.len() == want.len() && got.iter().zip(want).all(|(g, w)| (g - w).abs() < 0.005), "row {row}: {got:?} is not {want:?}");
    }

    /// The number of a cell in a table with one row for each category, box or slice.
    pub fn number(&mut self, row: usize, col: usize) -> f64 {
        let t = self.sheet().cell(row, col).text.clone();
        t.trim_matches(['[', ']']).parse().unwrap_or_else(|_| panic!("cell {row},{col} reads {t:?}"))
    }

    /// The middle of a table's cell on screen.
    pub fn cell_at(&self, title: &str, row: usize) -> Pos2 {
        let name = format!("{title} {}", row + 1);
        let cell = self.0.query_all_by_role_and_label(Role::Cell, &name).next().unwrap_or_else(|| panic!("no cell {name:?}"));
        cell.rect().center()
    }

    pub fn open_cell(&mut self, title: &str, row: usize) {
        self.press_at(self.cell_at(title, row), 2);
    }

    /// Double click a cell, type over it, Enter.
    pub fn type_cell(&mut self, title: &str, row: usize, text: &str) {
        self.open_cell(title, row);
        assert!(self.0.state().sidebar_state.editing.is_some(), "{title} {row} did not open");
        self.enter(text);
    }

    pub fn points(&self) -> Vec<(f64, f64)> {
        self.w().session.get_data_points().iter().map(|p| (p.px, p.py)).collect()
    }

    pub fn undo(&mut self) {
        self.press("Undo (Ctrl+Z)");
    }

    /// Wheel over the canvas, in the web app's notches of 100.
    pub fn wheel_at(&mut self, p: P, notches: f32) {
        self.0.hover_at(self.on(p));
        self.0.step();
        self.0.event(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: vec2(0.0, -notches), modifiers: Modifiers::NONE, phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel });
        self.0.run_steps(20);
    }

    pub fn canvas_middle(&self) -> P {
        let s = self.w().canvas_size;
        (s.0 as f32 / 2.0, s.1 as f32 / 2.0)
    }

    pub fn label_at(&self, words: &str) -> Pos2 {
        self.0.query_all_by_label_contains(words).next().unwrap_or_else(|| panic!("not on screen: {words:?}")).rect().center()
    }

    pub fn out_of_the_way(&mut self) {
        self.0.hover_at(pos2(2.0, 2.0));
        self.0.run_steps(2);
    }
}

impl App {
    pub fn assert_number_in(&mut self, row: usize, col: usize, want: f64) {
        let got = self.number(row, col);
        assert!((got - want).abs() < 0.005, "cell {row},{col}: {got} is not {want}");
    }

    /// The series in the sidebar's list.
    pub fn pick_series(&mut self, index: usize) {
        let at = self.0.query_all_by_role_and_label(Role::ComboBox, "Active series").next().expect("the list of series").rect().center();
        self.press_at(at, 1);
        let i = self.w().session.get_dataset_infos().into_iter().find(|i| i.index == index).expect("the series");
        let row = if self.w().session.records_points() { format!("{} ({})", i.name, i.point_count) } else { i.name };
        let at = self.0.query_all_by_label(&row).map(|n| n.rect().center()).max_by(|a, b| a.y.total_cmp(&b.y)).expect("its row");
        self.press_at(at, 1);
        assert_eq!(self.w().session.get_active_dataset_index(), index);
    }
}

impl App {
    /// Several boxes of one step.
    pub fn say_all(&mut self, values: &[&str]) {
        for v in values {
            self.say(v);
        }
    }

    /// Pan with the middle button.
    pub fn pan(&mut self, from: P, to: P) {
        let (a, b) = (self.on(from), self.on(to));
        self.0.hover_at(a);
        self.0.step();
        let press = |h: &mut Harness<'static, PlotTracerApp>, pos, pressed| h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Middle, pressed, modifiers: Modifiers::NONE });
        press(&mut self.0, a, true);
        self.0.step();
        for t in [0.5, 1.0] {
            self.0.hover_at(a + (b - a) * t);
            self.0.step();
        }
        press(&mut self.0, b, false);
        self.0.run_steps(3);
    }

    pub fn type_in(&mut self, field: &str, text: &str) {
        let at = self.0.query_all_by_role_and_label(Role::TextInput, field).next().unwrap_or_else(|| panic!("no field {field:?}")).rect().center();
        self.press_at(at, 1);
        self.enter(text);
    }
}

/// A folder of this test's own, empty.
pub fn folder(name: &str) -> std::path::PathBuf {
    let d = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("web-cases").join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

impl App {
    /// Until the file work is done.
    pub fn settle(&mut self) {
        self.0.step();
        self.until("the file work ends", |a| !a.0.state().errand.is_out() && a.w().documents.wanted.is_none());
    }

    pub fn save_to(&mut self, path: &std::path::Path) {
        self.0.state_mut().dialogs.answer_with(Some(path.to_path_buf()));
        self.press("Save Project");
        self.settle();
        assert_eq!(self.w().error, None);
        assert!(!self.w().is_dirty(), "saved");
    }

    /// Open Project, or Open Image, on this file.
    pub fn open_by(&mut self, button: &str, path: &std::path::Path) {
        self.0.state_mut().dialogs.answer_with(Some(path.to_path_buf()));
        self.press(button);
        if self.asked() {
            self.say_yes();
        }
        self.settle();
    }

    pub fn reopen(&mut self, path: &std::path::Path) {
        self.open_by("Open Project", path);
        assert_eq!(self.w().error, None);
    }

    pub fn capture(&mut self) {
        self.press("Capture figure");
        self.say_yes();
        assert!(self.w().figure_captured);
    }

    /// project.json of a saved project.
    pub fn saved(path: &std::path::Path) -> serde_json::Value {
        let files = plottracer_engine::zip_read::unzip_bounded(&std::fs::read(path).unwrap(), 1e9).unwrap();
        serde_json::from_slice(&files.iter().find(|f| f.0 == "project.json").unwrap().1).unwrap()
    }
}

impl App {
    /// Export from the menu, by its row ("CSV (.csv)"), to this file.
    pub fn export(&mut self, row: &str, path: &std::path::Path) {
        self.0.state_mut().dialogs.answer_with(Some(path.to_path_buf()));
        self.press("Export");
        self.press(row);
        self.settle();
        assert_eq!(self.w().error, None);
    }
}

impl App {
    /// Open a list and take a row of it.
    pub fn choose(&mut self, list: &str, row: &str) {
        let at = self.0.query_all_by_role_and_label(Role::ComboBox, list).next().unwrap_or_else(|| panic!("no list {list:?}")).rect().center();
        self.press_at(at, 1);
        let at = self.0.query_all_by_label_contains(row).map(|n| n.rect().center()).max_by(|a, b| a.y.total_cmp(&b.y)).unwrap_or_else(|| panic!("no row {row:?}"));
        self.press_at(at, 1);
    }

    /// Type a number over the one in this box.
    pub fn set(&mut self, name: &str, v: &str) {
        let at = self.0.query_all_by_role_and_label(Role::SpinButton, name).next().unwrap_or_else(|| panic!("no number {name:?}")).rect().center();
        self.press_at(at, 1);
        self.enter(v);
    }

    pub fn right_click(&mut self, p: P) {
        let pos = self.on(p);
        self.0.hover_at(pos);
        self.0.step();
        for pressed in [true, false] {
            self.0.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed, modifiers: Modifiers::NONE });
            self.0.step();
        }
        self.0.run_steps(3);
    }

    /// Fold the flyout by a press on the empty canvas, as a person does.
    pub fn fold(&mut self) {
        self.tap(1100.0, 850.0);
    }

    pub fn trace(&mut self, color: &str, tolerance: &str) {
        self.tool("Color trace");
        self.type_in("Color", color);
        self.set("Tolerance", tolerance);
        self.press("Trace");
        self.until("the trace", |a| !a.w().extraction.busy());
    }
}

impl App {
    /// One press along a path.
    pub fn stroke(&mut self, path: &[P]) {
        let at: Vec<Pos2> = path.iter().map(|p| self.on(*p)).collect();
        self.0.hover_at(at[0]);
        self.0.step();
        self.0.drag_at(at[0]);
        self.0.step();
        for w in at.windows(2) {
            for t in [0.33, 0.66, 1.0] {
                self.0.hover_at(w[0] + (w[1] - w[0]) * t);
                self.0.step();
            }
        }
        self.0.drop_at(at[at.len() - 1]);
        self.0.run_steps(3);
    }
}

impl App {
    /// Scroll a wide table to its last column.
    pub fn wheel_sideways(&mut self, over: &str) {
        let at = self.label_at(over);
        self.0.hover_at(at);
        self.0.step();
        for _ in 0..3 {
            self.0.event(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: vec2(-20.0, 0.0), modifiers: Modifiers::NONE, phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel });
            self.0.run_steps(20);
        }
    }
}
