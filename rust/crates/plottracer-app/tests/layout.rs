//! What has to hold of the window's layout however narrow it is or whatever is open: nothing over or out of anything.

mod driver;

use driver::{gpu, repo, App};
use egui::accesskit::Role;
use egui::{vec2, Rect};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use plottracer_app::app::PlotTracerApp;

fn window(width: f32) -> App {
    let mut h = Harness::builder().with_size(vec2(width, 940.0)).with_step_dt(1.0 / 60.0).wgpu_setup(gpu()).build_eframe(|cc| PlotTracerApp::new(cc));
    h.run_steps(5);
    App(h)
}

fn open(a: &mut App, file: &str) {
    a.0.state_mut().open_path(&repo().join(file));
    for _ in 0..1000 {
        a.0.step();
        if a.w().image.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    a.0.run_steps(5);
}

fn button(a: &App, name: &str) -> Rect {
    a.0.get_by_role_and_label(Role::Button, name).rect()
}

fn apart(all: &[(&str, Rect)], window: Rect) {
    for (i, (name, r)) in all.iter().enumerate() {
        assert!(window.contains_rect(*r), "{name} is out of the window: {r:?}");
        for (other, o) in &all[i + 1..] {
            assert!(!r.shrink(1.0).intersects(*o), "{name} is under {other}: {r:?} {o:?}");
        }
    }
}

#[test]
fn the_top_bar_takes_a_second_row_where_one_is_too_short() {
    for width in [900.0, 1000.0, 1440.0] {
        let mut a = window(width);
        open(&mut a, "samples/xy-stress-strain.png");
        a.0.state_mut().w.zoom_to(1.0);
        a.0.run_steps(3);
        let names = ["Open Image", "XY", "Open Project", "Save Project", "Export", "Grid Removal", "Zoom 100%", "Hide all marks on the figure (H)", "Settings", "Help (F1)"];
        let all: Vec<_> = names.iter().map(|n| (*n, button(&a, n))).collect();
        apart(&all, Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 940.0)));
        assert_eq!(all[0].1.center().y == all[9].1.center().y, width > 1200.0, "one row where there is room for it");
    }
}

/// As the web app's bar wraps: a group at a time, the next row from the left.
#[test]
fn only_the_groups_without_room_go_to_the_second_row() {
    // how much the groups need, whatever the font: a window just short of it has no room for the last one
    let wide = window(1700.0);
    let spare = button(&wide, "Hide all marks on the figure (H)").left() - button(&wide, "Grid Removal").right();
    let width = (1700.0 - spare).round() + 30.0;
    let mut a = window(width);
    open(&mut a, "samples/xy-stress-strain.png");
    let first = button(&a, "Open Image").center().y;
    let redo = button(&a, "Redo (Ctrl+Y or Ctrl+Shift+Z)");
    let settings = button(&a, "Settings");
    a.shot("top-bar-two-rows");
    assert!((redo.center().y - first).abs() < 3.0, "undo and redo stay on the first row: {redo:?}");
    assert!(redo.right() > width - 30.0, "at its right end: {redo:?}");
    assert!(settings.top() > redo.bottom() && settings.left() < 40.0, "the settings start the second: {settings:?}");
}

#[test]
fn a_questions_words_stand_clear_of_its_edge() {
    let mut a = window(1272.0);
    open(&mut a, "samples/xy-stress-strain.png");
    a.0.get_by_role_and_label(Role::Button, "Capture figure").click();
    a.0.run_steps(4);
    a.shot("question-1272");
    let words = a.0.get_by_label_contains("Capture this figure?").rect();
    let ok = button(&a, "Capture");
    let frame = a.0.ctx.memory(|m| m.area_rect(egui::Id::unique("question"))).expect("the question is up");
    for (what, room) in [("left", words.left() - frame.left()), ("top", words.top() - frame.top()), ("right", frame.right() - ok.right()), ("bottom", frame.bottom() - ok.bottom())] {
        assert!(room >= 20.0, "{what}: {room}");
    }
}

#[test]
fn in_a_narrow_window_the_bottom_bar_keeps_the_pager_clear_of_the_tip() {
    for width in [1000.0, 900.0] {
    let mut a = window(width);
    open(&mut a, "samples/multipage-figures.pdf");
    let words = ["Page 1 / 3", "source PDF included", "Not calibrated"];
    let mut all: Vec<_> = words.iter().map(|w| (*w, a.0.get_by_label_contains(w).rect())).collect();
    // the sign for the key tips is there where the font leaves it room
    all.extend(a.0.query_by_label_contains("for shortcuts").map(|n| ("for shortcuts", n.rect())));
    for b in ["Previous PDF page", "Next PDF page", "+ Extract another graph"] {
        all.push((b, button(&a, b)));
    }
    apart(&all, Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 940.0)));
    }
}

#[test]
fn a_long_row_of_the_calibration_card_goes_on_below_instead_of_widening_the_card() {
    let a = App::over("Polar", "polar-diffusion-rate");
    let canvas = a.w().canvas_size.0 as f32;
    let answers: Vec<_> = ["Degrees", "Clockwise"].iter().map(|n| (*n, a.0.get_by_role_and_label(Role::RadioButton, n).rect())).collect();
    let last = a.0.get_by_role_and_label(Role::CheckBox, "Log radial").rect();
    assert!(answers[1].1.top() > answers[0].1.top(), "on a second row");
    assert!(last.height() < 30.0, "its words stay on one line: {last:?}");
    assert!(last.right() - answers[0].1.left() < canvas / 2.0);
    // a question is not parted from its answers
    let (q, first) = (a.0.get_by_label("Direction").rect(), a.0.get_by_role_and_label(Role::RadioButton, "Anticlockwise").rect());
    assert!((q.center().y - first.center().y).abs() < 6.0, "{q:?} {first:?}");
}

#[test]
fn a_table_with_nothing_in_it_says_how_to_start_inside_its_frame() {
    let mut a = window(1440.0);
    let hint = |a: &App| a.0.query_by_label_contains("No points yet").map(|n| n.rect());
    assert!(hint(&a).is_none(), "nothing is asked for before there are axes");
    open(&mut a, "samples/xy-stress-strain.png");
    a.press("Capture figure");
    a.say_yes();
    let t = driver::truth("xy-stress-strain");
    let k = &t["calibration"]["anchors"];
    a.mark(driver::px(&k["y2"]), driver::px(&k["x2"]));
    a.walk_anchors(&t);
    a.calibrate();
    let r = hint(&a).expect("the hint");
    let sheet = button_of_series(&a);
    assert!(r.left() < sheet.left(), "from the frame's own edge: {r:?} {sheet:?}");
    assert!(r.left() > a.0.get_by_label("DATA POINTS").rect().left() + 4.0, "set in from it");
}

fn button_of_series(a: &App) -> Rect {
    a.0.get_by_role_and_label(Role::ColumnHeader, "Series 1").rect()
}

/// On a screen at 150%, as David's: one point is one and a half pixels, and what is not on whole pixels is washed out.
#[test]
fn thin_lines_are_one_sharp_pixel_of_their_own_color_at_150_percent() {
    let mut h = Harness::builder().with_size(vec2(1200.0, 800.0)).with_pixels_per_point(1.5).with_step_dt(1.0 / 60.0).wgpu_setup(gpu()).build_eframe(|cc| PlotTracerApp::new(cc));
    h.run_steps(5);
    let mut a = App(h);
    open(&mut a, "samples/scatter-crosslink-modulus.png");
    a.0.get_by_role_and_label(Role::Button, "Capture figure").click();
    a.0.run_steps(4);
    a.say_yes();
    a.0.run_steps(30);
    a.shot("at-150-percent");
    let auto = button(&a, "Automatic axis detection");
    let plain = button(&a, "Reset calibration");
    let list = a.0.get_by_role_and_label(Role::ComboBox, "Active series").rect();
    let canvas = a.w().canvas_size;
    let from = a.0.state().canvas_origin();
    if !driver::draws(&mut a.0) {
        return;
    }
    let picture = a.0.render().expect("a picture");
    let hex = |x: f32, y: f32| { let p = picture.get_pixel(x as u32, y as u32).0; format!("{:02x}{:02x}{:02x}", p[0], p[1], p[2]) };
    // how many pixels in a row hold each color, going across an edge
    let across = |x: f32, y: f32, (dx, dy): (f32, f32)| {
        let mut runs: Vec<(String, usize)> = Vec::new();
        for i in -6..=6 {
            let c = hex((x * 1.5).round() + dx * i as f32, (y * 1.5).round() + dy * i as f32);
            match runs.last_mut().filter(|r| r.0 == c) {
                Some(r) => r.1 += 1,
                None => runs.push((c, 1)),
            }
        }
        runs
    };
    let one = |runs: &[(String, usize)], color: &str, beside: [&str; 2], what: &str| {
        let at = runs.iter().position(|r| r.0 == color).unwrap_or_else(|| panic!("{what}: no {color} in {runs:?}"));
        assert_eq!(runs[at].1, 1, "{what}: {runs:?}");
        assert_eq!([runs[at - 1].0.as_str(), runs[at + 1].0.as_str()], beside, "{what}: {runs:?}");
    };
    let (right, bottom) = (from.x + canvas.0 as f32, from.y + canvas.1 as f32);
    one(&across(right, from.y + 20.0, (1.0, 0.0)), "cad3dd", ["f2f2f2", "f5f6f7"], "beside the panel");
    one(&across(700.0, from.y, (0.0, 1.0)), "cad3dd", ["f5f6f7", "f2f2f2"], "under the top bar");
    one(&across(700.0, bottom, (0.0, 1.0)), "cad3dd", ["f2f2f2", "f5f6f7"], "over the bottom bar");
    one(&across(auto.left() + 20.0, auto.top(), (0.0, 1.0)), "167782", ["ffffff", "dff0f2"], "an automatic button");
    one(&across(plain.left() + 20.0, plain.top(), (0.0, 1.0)), "767676", ["ffffff", "efefef"], "a plain button");
    one(&across(list.left() + 60.0, list.top(), (0.0, 1.0)), "cad3dd", ["f5f6f7", "ffffff"], "the list of series");
}

/// In a window of odd size the figure's middle falls between two pixels, and the card then picks a side anew along
/// every edge: a bar's top came out dashed (seen in Firefox, 2026-12-24).
#[test]
fn at_100_percent_each_pixel_on_screen_is_one_of_the_figures_own_in_a_window_of_any_size() {
    for (width, height) in [(1200.0, 900.0), (1201.0, 900.0), (1200.0, 901.0), (1201.0, 901.0)] {
        let mut h = Harness::builder().with_size(vec2(width, height)).with_step_dt(1.0 / 60.0).wgpu_setup(gpu()).build_eframe(|cc| PlotTracerApp::new(cc));
        h.run_steps(5);
        let mut a = App(h);
        open(&mut a, "samples/bar-grouped-viability.png");
        a.0.state_mut().w.zoom_to(1.0);
        a.0.run_steps(5);
        let (view, from) = (a.w().view, a.0.state().canvas_origin());
        let corner = (f64::from(from.x) + view.offset_x, f64::from(from.y) + view.offset_y);
        assert!([corner.0, corner.1].iter().all(|c| (c - c.round()).abs() < 1e-3), "the figure starts at {corner:?} at {width} x {height}");
        if !driver::draws(&mut a.0) {
            return;
        }
        let picture = a.0.render().expect("a picture");
        let img = a.w().image.clone().expect("a figure");
        // around the first pair of bars, clear of the tools and the banner
        let wrong = (560..600).flat_map(|y| (130..260).map(move |x| (x, y))).filter(|&(x, y)| {
            let i = (y * img.width + x) * 4;
            picture.get_pixel((corner.0.round() + x as f64) as u32, (corner.1.round() + y as f64) as u32).0[..3] != img.rgba[i..i + 3]
        });
        assert_eq!(wrong.count(), 0, "pixels that are not the figure's at {width} x {height}");
    }
}

/// The buttons end every question: a short one asked after a long one once kept the long one's height, empty below.
#[test]
fn every_question_is_as_tall_as_its_words_and_names_what_its_button_does() {
    use plottracer_app::workspace::{AfterDiscard, Confirm};
    let mut a = window(1272.0);
    open(&mut a, "samples/xy-stress-strain.png");
    let all = [
        ("capture", Confirm::Capture),
        ("discard", Confirm::Discard(Box::new(AfterDiscard::StartChallenge))),
        ("reset", Confirm::ResetCalibration),
        ("clear", Confirm::ClearPoints),
        ("delete", Confirm::DeleteSeries { index: 0, name: "Series 1".into(), points: 7 }),
        ("remove", Confirm::RemoveFigure),
    ];
    for (name, q) in all {
        let yes = q.words().2;
        a.0.state_mut().w.confirm = Some(q);
        a.0.run_steps(6);
        a.shot(&format!("question-{name}"));
        let (yes, no) = (a.0.get_all_by_role_and_label(Role::Button, yes).last().unwrap().rect(), button(&a, "Cancel"));
        let frame = a.0.ctx.memory(|m| m.area_rect(egui::Id::unique("question"))).unwrap();
        assert!((20.0..=30.0).contains(&(frame.bottom() - yes.bottom())), "{name}: {} under the buttons", frame.bottom() - yes.bottom());
        assert_eq!((yes.height(), yes.top()), (no.height(), no.top()), "{name}: the two buttons are alike");
        a.0.state_mut().w.confirm = None;
        a.0.run_steps(2);
    }
}
