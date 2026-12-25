//! A PDF and a TIFF of several pages, opened and turned as a user does it; what a figure from a PDF says of itself; and
//! the graph type suggestion. Pictures go to `target/screenshots`.

mod driver;

use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use plottracer_app::app::PlotTracerApp;
use plottracer_models::reader::ModelDirs;
use plottracer_models::Models;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

type Window<'a> = Harness<'a, PlotTracerApp>;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn window<'a>() -> Window<'a> {
    let mut h = Harness::builder().with_size(egui::vec2(1440.0, 940.0)).wgpu_setup(driver::gpu()).build_eframe(|cc| PlotTracerApp::new(cc));
    h.run_steps(3);
    h
}

fn shot(h: &mut Window, name: &str) {
    let out = repo().join("rust/target/screenshots");
    std::fs::create_dir_all(&out).unwrap();
    // to look at: a graphics card in software can take too long over it
    if let Ok(picture) = h.render() {
        picture.save(out.join(format!("paged-{name}.png"))).unwrap();
    }
}

fn press(h: &mut Window, label: &str) {
    h.get_by_role_and_label(Role::Button, label).click();
    h.run_steps(3);
}

/// Draw until it is so.
fn until(h: &mut Window, what: &str, so: impl Fn(&PlotTracerApp) -> bool) {
    let start = Instant::now();
    while !so(h.state()) {
        assert!(start.elapsed() < Duration::from_secs(120), "never: {what}");
        h.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    h.run_steps(3);
}

fn settle(h: &mut Window) {
    until(h, "the file work ends", |a| !a.errand.is_out() && a.w.documents.wanted.is_none());
}

fn open(h: &mut Window, path: &Path) {
    h.state_mut().dialogs.answer_with(Some(path.to_path_buf()));
    press(h, "Open Image");
    settle(h);
}

fn capture(h: &mut Window) {
    press(h, "Capture figure");
    driver::say_yes(h);
}

fn enabled(h: &Window, label: &str) -> bool {
    !h.get_by_role_and_label(Role::Button, label).accesskit_node().is_disabled()
}

const LOSES: &str = "The calibration or data points of this figure have not been saved or exported.";

#[test]
fn a_pdf_opens_at_its_first_page_and_its_pages_are_turned_in_the_bottom_bar() {
    let mut h = window();
    open(&mut h, &repo().join("samples/multipage-figures.pdf"));
    assert_eq!(h.state().w.error, None);
    h.get_by_label("Page 1 / 3");
    h.get_by_label("multipage-figures.pdf \u{b7} p.1");
    assert!(!enabled(&h, "Previous PDF page") && enabled(&h, "Next PDF page"));
    let long = h.state().w.image.as_ref().map(|i| i.width.max(i.height)).unwrap();
    assert!((2990..=3001).contains(&long), "{long}");
    shot(&mut h, "1-pdf");
    let first = h.state().w.image.clone().unwrap();
    press(&mut h, "Next PDF page");
    settle(&mut h);
    h.get_by_label("Page 2 / 3");
    h.get_by_label("multipage-figures.pdf \u{b7} p.2");
    assert!(*h.state().w.image.as_ref().unwrap() != first);
    press(&mut h, "Next PDF page");
    settle(&mut h);
    h.get_by_label("Page 3 / 3");
    assert!(!enabled(&h, "Next PDF page"));

    // work on this page is asked about before it is left
    capture(&mut h);
    h.state_mut().w.commit();
    press(&mut h, "Previous PDF page");
    h.get_by_label(LOSES);
    press(&mut h, "Cancel");
    settle(&mut h);
    h.get_by_label("Page 3 / 3");
    press(&mut h, "Previous PDF page");
    driver::say_yes(&mut h);
    settle(&mut h);
    h.get_by_label("Page 2 / 3");
    assert!(!h.state().w.figure_captured && !h.state().w.is_dirty());
}

#[test]
fn another_graph_is_taken_from_the_same_document() {
    let mut h = window();
    open(&mut h, &repo().join("samples/multipage-figures.pdf"));
    press(&mut h, "Next PDF page");
    settle(&mut h);
    capture(&mut h);
    press(&mut h, "+ Extract another graph");
    settle(&mut h);
    h.get_by_label("Figure 2 of 2");
    h.get_by_label("Page 1 / 3");
    assert!(!h.state().w.figure_captured);
    shot(&mut h, "2-another");
    // the first figure is where it was, and has no pages to turn: that would replace it
    press(&mut h, "Previous figure");
    h.get_by_label("multipage-figures.pdf \u{b7} p.2");
    assert!(h.state().w.figure_captured && h.query_by_label("Next PDF page").is_none());
    // its document is still behind it
    press(&mut h, "+ Extract another graph");
    settle(&mut h);
    h.get_by_label("Figure 3 of 3");
}

/// Today's app loses both figures here without a word.
#[test]
fn the_work_that_waits_behind_another_graph_is_asked_about() {
    let mut h = window();
    open(&mut h, &repo().join("samples/multipage-figures.pdf"));
    capture(&mut h);
    h.state_mut().w.commit();
    press(&mut h, "+ Extract another graph");
    settle(&mut h);
    h.get_by_label("Figure 2 of 2");
    assert!(h.state().w.is_dirty());
    h.state_mut().dialogs.answer_with(Some(repo().join("samples/xy-stress-strain.png")));
    press(&mut h, "Open Image");
    settle(&mut h);
    h.get_by_label(LOSES);
    press(&mut h, "Cancel");
    h.get_by_label("Figure 2 of 2");
}

#[test]
fn a_tiff_of_several_pages_is_a_document_too() {
    let mut h = window();
    open(&mut h, &repo().join("rust/golden/data/tiff/three-pages.tif"));
    h.get_by_label("Page 1 / 3");
    press(&mut h, "Next PDF page");
    settle(&mut h);
    h.get_by_label("Page 2 / 3");
    assert_eq!(h.state().w.image.as_ref().map(|i| (i.width, i.height)), Some((40, 70)));
    // one page is no document to turn
    open(&mut h, &repo().join("rust/golden/data/tiff/rgb-lzw.tif"));
    assert!(h.state().w.image.as_ref().is_some_and(|i| i.width == 61) && h.query_by_label("Next PDF page").is_none());
}

/// F4 of the 2026-12-23 review: the first page alone decided whether a document opened.
#[test]
fn a_document_whose_first_page_is_broken_opens_at_the_next() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("paged");
    std::fs::create_dir_all(&dir).unwrap();
    let mut file = b"II*\0\x08\0\0\0".to_vec();
    let pages = [(0u32, 40u32), (60, 40)];
    for (i, (w, h)) in pages.into_iter().enumerate() {
        let size = 2 + 12 * 9 + 4;
        let data = file.len() as u32 + size;
        file.extend(9u16.to_le_bytes());
        for (tag, value) in [(256u16, w), (257, h), (258, 8), (259, 1), (262, 1), (273, data), (277, 1), (278, h), (279, w * h)] {
            file.extend(tag.to_le_bytes());
            file.extend(4u16.to_le_bytes());
            file.extend(1u32.to_le_bytes());
            file.extend(value.to_le_bytes());
        }
        file.extend(if i + 1 < pages.len() { data + w * h } else { 0 }.to_le_bytes());
        file.extend(vec![200u8; (w * h) as usize]);
    }
    let at = dir.join("first-broken.tif");
    std::fs::write(&at, file).unwrap();
    let mut h = window();
    open(&mut h, &at);
    h.get_by_label("Page 2 / 2");
    h.get_by_label("Page 2 is shown: page 1 could not be drawn.");
    assert!(h.state().w.image.as_ref().is_some_and(|i| i.width == 60));
}

#[test]
fn a_document_that_cannot_be_read_is_refused_in_words() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("paged");
    std::fs::create_dir_all(&dir).unwrap();
    for (name, bytes, says) in [("broken.pdf", b"%PDF-1.7 and nothing".as_slice(), "Could not open that PDF."), ("broken.tif", b"II*\0\xff\xff\xff\x7f".as_slice(), "Could not open that TIFF.")] {
        std::fs::write(dir.join(name), bytes).unwrap();
        let mut h = window();
        open(&mut h, &dir.join(name));
        // and why
        h.get_by_label_contains(&format!("{says} "));
        assert!(h.state().w.image.is_none());
    }
}

#[test]
fn a_figure_drawn_in_its_pdf_says_so_and_is_read_from_its_drawing() {
    const DRAWN: &str = "Drawn as vectors in the PDF: Find lines reads its lines from the drawing.";
    let mut h = window();
    open(&mut h, &repo().join("rust/fixtures/engine/vector/labels-linear.pdf"));
    assert!(h.query_by_label(DRAWN).is_none(), "a page is not a figure yet");
    capture(&mut h);
    until(&mut h, "the page is read", |a| a.w.extraction.inputs.drawing.is_some());
    h.get_by_label(DRAWN);
    shot(&mut h, "3-drawn");

    // zoomed in, the part in view is drawn sharp once the view holds still
    if !driver::draws(&mut h) {
        return;
    }
    let before = h.render().unwrap();
    let fit = h.state().w.view.scale;
    let (cx, cy) = h.state().w.image.as_ref().map(|i| (i.width as f64 * 0.2, i.height as f64 * 0.8)).unwrap();
    h.state_mut().w.center_on(cx, cy, 4.0);
    assert!(h.state().w.view.scale > fit && h.state().w.view.scale > 1.0);
    h.run_steps(2);
    let coarse = h.render().unwrap();
    let start = Instant::now();
    let mut sharp = h.render().unwrap();
    while start.elapsed() < Duration::from_secs(60) && sharp == coarse {
        h.step();
        std::thread::sleep(Duration::from_millis(20));
        sharp = h.render().unwrap();
    }
    assert!(sharp != coarse && coarse != before);
    coarse.save(repo().join("rust/target/screenshots/paged-4-coarse.png")).unwrap();
    shot(&mut h, "4-sharp");

    // turned a quarter, the drawing goes with the picture
    let was = h.state().w.extraction.inputs.drawing.as_ref().map(|d| d.text[0].r#box).unwrap();
    let height = h.state().w.image.as_ref().map(|i| i.height as f64).unwrap();
    h.state_mut().w.edit_image(plottracer_engine::image_edit::ImageEditOp::RotateCw);
    h.step();
    assert!(h.state().w.extraction.inputs.drawing.is_none(), "it does not lie where the picture now is");
    until(&mut h, "the drawing is placed again", |a| a.w.extraction.inputs.drawing.is_some());
    let now = h.state().w.extraction.inputs.drawing.as_ref().map(|d| d.text[0].r#box).unwrap();
    assert!((now.x0 - (height - was.y1)).abs() < 1.5 && (now.y0 - was.x0).abs() < 1.5, "{was:?} {now:?}");
}

#[test]
fn the_classifiers_suggest_a_graph_type_for_what_is_opened() {
    let dirs = ModelDirs::find();
    let mut h = window();
    h.state_mut().use_models(Models::new(dirs, None));
    let answered = |h: &mut Window, n: usize| until(h, "the classifiers answer", |a| a.w.suggestion.answered >= n);
    open(&mut h, &repo().join("samples/pie-filler-composition.png"));
    answered(&mut h, 1);
    assert_eq!((h.state().w.suggestion.shown.as_deref(), h.state().w.config_id.as_str()), (Some("pie"), "pie"));
    assert!(!h.state().w.can_undo() && !h.state().w.is_dirty(), "the figure was only just opened");
    press(&mut h, "Pie / Donut");
    shot(&mut h, "5-suggested");
    // a type picked by hand stays, and the suggestion is still shown
    h.get_by_role_and_label(Role::Button, "XY").click();
    h.run_steps(3);
    assert_eq!(h.state().w.config_id, "xy");
    capture(&mut h);
    answered(&mut h, 2);
    assert_eq!((h.state().w.suggestion.shown.as_deref(), h.state().w.config_id.as_str()), (Some("pie"), "xy"));
    press(&mut h, "XY");
    shot(&mut h, "6-suggested-not-used");
}

#[test]
fn a_page_is_not_classified_until_its_figure_is_captured() {
    let mut h = window();
    h.state_mut().use_models(Models::new(ModelDirs::find(), None));
    open(&mut h, &repo().join("rust/fixtures/engine/vector/heatmap.pdf"));
    h.run_steps(5);
    assert_eq!(h.state().w.suggestion.answered, 0);
    capture(&mut h);
    until(&mut h, "the classifiers answer", |a| a.w.suggestion.answered == 1);
    if let Some(t) = h.state().w.suggestion.shown.clone() {
        // the switch after a capture is a change that can be taken back
        assert_eq!(h.state().w.config_id, t);
        assert!(h.state().w.can_undo() && h.state().w.figure_captured);
    }
}

#[test]
fn a_project_reopened_still_has_its_document_and_its_drawing() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("paged-project");
    std::fs::create_dir_all(&dir).unwrap();
    let at = dir.join("saved.zip");
    let mut h = window();
    open(&mut h, &repo().join("rust/fixtures/engine/vector/labels-linear.pdf"));
    capture(&mut h);
    until(&mut h, "the page is read", |a| a.w.extraction.inputs.drawing.is_some());
    // the axes from the figure's own labels, as the button does it
    h.get_by_role_and_label(Role::Button, "Automatic axis detection").click();
    // only the frames the app asks for, as in a window nobody touches
    h.run();
    // the card's own, not the rail's
    let ends = |h: &Window| h.query_all_by_role_and_label(Role::Button, "Calibrate").map(|n| n.rect().center()).max_by(|a, b| a.x.total_cmp(&b.x)).unwrap();
    let at_rest = ends(&h);
    h.hover_at(at_rest);
    h.run_steps(3);
    assert_eq!(ends(&h), at_rest, "the card has come to rest before the pointer reaches it");
    shot(&mut h, "7-detected");
    h.drag_at(at_rest);
    h.step();
    h.drop_at(at_rest);
    h.run_steps(3);
    assert!(h.state().w.session.is_calibrated(), "{:?}", h.state().w.session.get_calibration_error());
    let labels = h.state().w.extraction.inputs.drawing.as_ref().map(|d| d.text.clone()).unwrap();
    h.state_mut().dialogs.answer_with(Some(at.clone()));
    press(&mut h, "Save Project");
    settle(&mut h);
    assert_eq!(h.state().w.error, None);

    let mut h = window();
    h.state_mut().dialogs.answer_with(Some(at));
    press(&mut h, "Open Project");
    settle(&mut h);
    until(&mut h, "the page is read again", |a| a.w.extraction.inputs.drawing.is_some());
    assert!(h.state().w.extraction.inputs.drawing.as_ref().unwrap().text == labels);
    // a project shows no pages to turn, but another graph can be taken from its document
    assert!(h.query_by_label("Next PDF page").is_none());
    press(&mut h, "+ Extract another graph");
    settle(&mut h);
    h.get_by_label("Figure 2 of 2");
}
