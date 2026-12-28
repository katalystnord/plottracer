//! Opening, saving, several figures and exporting, driven as a user drives them. Pictures go to
//! `target/screenshots`.

mod driver;

use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use plottracer_app::app::PlotTracerApp;
use plottracer_engine::base64::{base64_to_bytes, bytes_to_base64};
use plottracer_engine::project_container::{deserialize_multi_figure_zip, deserialize_project_zip};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

type Window<'a> = Harness<'a, PlotTracerApp>;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn window<'a>() -> Window<'a> {
    let mut h = driver::on_gpu(Harness::builder().with_size(egui::vec2(1440.0, 940.0))).build_eframe(|cc| PlotTracerApp::new(cc));
    h.run_steps(3);
    h
}

fn shot(h: &mut Window, name: &str) {
    let out = repo().join("target/screenshots");
    std::fs::create_dir_all(&out).unwrap();
    // to look at: a graphics card in software can take too long over it
    if let Ok(picture) = h.render() {
        picture.save(out.join(format!("documents-{name}.png"))).unwrap();
    }
}

/// A folder of this test's own, empty.
fn folder(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join("documents").join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn press(h: &mut Window, label: &str) {
    h.get_by_role_and_label(Role::Button, label).click();
    h.run_steps(3);
}

fn chord(h: &mut Window, m: egui::Modifiers, k: egui::Key) {
    h.key_press_modifiers(m, k);
    h.run_steps(3);
}

/// Draw until the file work is done.
fn settle(h: &mut Window) {
    // a file is written through to the disk, which takes long while the disk is busy
    let start = std::time::Instant::now();
    while start.elapsed().as_secs() < 120 {
        h.step();
        if !h.state().errand.is_out() && h.state().w.documents.wanted.is_none() {
            h.run_steps(3);
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the file work never ended");
}

fn answer(h: &mut Window, p: &Path) {
    h.state_mut().dialogs.answer_with(Some(p.to_path_buf()));
}

fn sample(name: &str) -> String {
    format!("data:image/png;base64,{}", bytes_to_base64(&std::fs::read(repo().join("samples").join(name)).unwrap()))
}

/// Two axes from 0 to 10 and 0 to 100 over a sample figure, and one series.
fn plot_data(points: &[(f64, f64)]) -> Value {
    json!({
        "version": [4, 2],
        "axesColl": [{ "name": "XY", "type": "XYAxes", "isLogX": false, "isLogY": false, "calibrationPoints": [
            { "px": 100, "py": 400, "dx": "0", "dy": "0", "dz": null }, { "px": 500, "py": 400, "dx": "10", "dy": "0", "dz": null },
            { "px": 100, "py": 400, "dx": "0", "dy": "0", "dz": null }, { "px": 100, "py": 100, "dx": "0", "dy": "100", "dz": null }] }],
        "datasetColl": [{ "name": "cure", "axesName": "XY", "colorRGB": [200, 0, 0, 255],
            "data": points.iter().map(|(x, y)| json!({ "x": x, "y": y })).collect::<Vec<_>>() }],
        "measurementColl": []
    })
}

fn one_figure(dir: &Path) -> PathBuf {
    let p = json!({
        "plotTracerProject": 1, "image": { "dataURL": sample("errorbar-tensile-cure.png"), "fileName": "cure.png" },
        "plotData": plot_data(&[(200.0, 300.0), (300.0, 250.0), (400.0, 200.0)]),
        "measureScale": { "unitPerPx": 0.5, "unit": "mm" },
        "measurements": [{ "id": "m1", "tool": "distance", "points": [{ "x": 100, "y": 100 }, { "x": 200, "y": 100 }], "label": "50 mm", "labelAt": { "x": 150, "y": 100 } }],
        "provenance": { "source": { "name": "paper.pdf", "page": 3 } }
    });
    let at = dir.join("one.json");
    std::fs::write(&at, p.to_string()).unwrap();
    at
}

fn three_figures(dir: &Path) -> PathBuf {
    let figure = |name: &str, image: &str, points: &[(f64, f64)]| json!({ "name": name, "image": { "dataURL": sample(image), "fileName": image }, "plotData": plot_data(points) });
    let m = json!({
        "plotTracerProject": 1, "activeFigure": 1, "figures": [
            figure("Cure", "errorbar-tensile-cure.png", &[(200.0, 300.0)]),
            figure("Modulus", "scatter-crosslink-modulus.png", &[(300.0, 250.0), (400.0, 200.0)]),
            figure("Bars", "bar-tensile-strength.png", &[])]
    });
    let clock = plottracer_app::clock::now();
    let multi = plottracer_engine::project_file::deserialize_multi_figure_project(&m, &clock).unwrap();
    // written by the engine, whose archives are checked against the TypeScript's
    let figures: Vec<_> = multi
        .figures
        .iter()
        .map(|f| plottracer_engine::project_file::FigureToSave {
            graph: None,
            source: Default::default(),
            name: f.name.clone(),
            session: &f.project,
            image_data_url: f.project.image_data_url.clone(),
            image_file_name: f.project.image_file_name.clone(),
            measures: None,
            provenance: None,
        })
        .collect();
    let file = plottracer_engine::project_file::serialize_multi_figure_project(&figures, 1.0, None, None).unwrap();
    let at = dir.join("three.zip");
    std::fs::write(&at, plottracer_engine::project_container::serialize_multi_figure_zip(&file, &clock).unwrap()).unwrap();
    at
}

fn points(h: &Window) -> usize {
    h.state().w.session.get_data_points().len()
}

/// A change by the person: every point of the series cleared.
fn clear_points(h: &mut Window) {
    press(h, "Clear all points in the active series");
    driver::say_yes(h);
    assert!(h.state().w.is_dirty());
}

const LOSES: &str = "The calibration or data points of this figure have not been saved or exported.";

#[test]
fn a_project_opens_through_its_button_and_saves_through_its_key() {
    let d = folder("open-save");
    let mut h = window();
    answer(&mut h, &one_figure(&d));
    press(&mut h, "Open Project");
    settle(&mut h);
    assert!(h.state().w.session.is_calibrated() && points(&h) == 3 && h.state().w.image.is_some() && !h.state().w.is_dirty());
    h.get_by_label("paper.pdf \u{b7} p.3");
    shot(&mut h, "01-project");

    clear_points(&mut h);
    let to = d.join("saved.zip");
    answer(&mut h, &to);
    chord(&mut h, egui::Modifiers::COMMAND, egui::Key::S);
    settle(&mut h);
    assert_eq!(h.state().dialogs.last_offered.as_deref(), Some("project_cure.zip"));
    assert!(!h.state().w.is_dirty(), "a saved document is not unsaved work");
    let p = deserialize_project_zip(&std::fs::read(&to).unwrap(), &plottracer_app::clock::now()).unwrap();
    assert_eq!(p.image_data_url, sample("errorbar-tensile-cure.png"), "the picture's own bytes are saved, not a copy of its pixels");
    assert_eq!((p.measurements.len(), p.measure_scale.map(|s| s.unit)), (1, Some("mm".into())));
    assert_eq!(p.provenance.source.and_then(|s| s.page), Some(3.0));
    assert_eq!(std::fs::read_dir(&d).unwrap().count(), 2, "nothing is left beside the saved file");
}

#[test]
fn the_source_document_is_saved_with_the_project_and_comes_back() {
    let d = folder("source");
    let mut h = window();
    h.state_mut().open_path(&one_figure(&d));
    let paper = std::fs::read(repo().join("samples/multipage-figures.pdf")).unwrap();
    let source = plottracer_engine::project_save_inputs::SourceDocument { name: Some("paper.pdf".into()), bytes: paper.clone() };
    h.state_mut().w.documents.source = Some(source.into());
    let to = d.join("saved.zip");
    answer(&mut h, &to);
    press(&mut h, "Save Project");
    settle(&mut h);
    let mut again = window();
    answer(&mut again, &to);
    press(&mut again, "Open Project");
    settle(&mut again);
    let source = again.state().w.documents.source.clone().expect("the paper is in the project");
    assert_eq!((source.name.as_deref(), source.bytes == paper), (Some("paper.pdf"), true));
    again.get_by_role_and_label(Role::Button, "+ Extract another graph");
}

#[test]
fn a_canceled_dialog_changes_nothing() {
    let d = folder("cancel");
    let mut h = window();
    h.state_mut().open_path(&one_figure(&d));
    clear_points(&mut h);
    h.state_mut().dialogs.answer_with(None);
    press(&mut h, "Save Project");
    settle(&mut h);
    assert!(h.state().w.is_dirty() && h.state().w.error.is_none());
}

#[test]
fn a_file_that_cannot_be_written_is_said_so_and_stays_unsaved() {
    let d = folder("unwritable");
    let mut h = window();
    h.state_mut().open_path(&one_figure(&d));
    clear_points(&mut h);
    answer(&mut h, &d.join("no/such/folder.zip"));
    press(&mut h, "Save Project");
    settle(&mut h);
    let e = h.state().w.error.clone().unwrap();
    assert!(e.starts_with("Could not save the project - "), "{e}");
    h.get_by_label(&e);
    assert!(h.state().w.is_dirty());
}

#[test]
fn a_change_made_while_the_file_is_written_stays_unsaved() {
    let d = folder("while-saving");
    let mut h = window();
    h.state_mut().open_path(&one_figure(&d));
    clear_points(&mut h);
    answer(&mut h, &d.join("saved.zip"));
    h.get_by_role_and_label(Role::Button, "Save Project").click();
    while !h.state().errand.is_out() {
        h.step();
    }
    h.state_mut().w.undo();
    settle(&mut h);
    assert!(d.join("saved.zip").is_file() && h.state().w.is_dirty());
}

#[test]
fn unsaved_work_is_asked_about_before_another_document_opens() {
    let d = folder("guard");
    let file = one_figure(&d);
    let mut h = window();
    h.state_mut().open_path(&file);
    clear_points(&mut h);
    answer(&mut h, &file);
    chord(&mut h, egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::O);
    h.get_by_label(LOSES);
    shot(&mut h, "02-guard");
    press(&mut h, "Cancel");
    settle(&mut h);
    assert_eq!(points(&h), 0, "nothing opened");
    chord(&mut h, egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::O);
    driver::say_yes(&mut h);
    settle(&mut h);
    assert_eq!(points(&h), 3);
    assert!(!h.state().w.is_dirty());
}

#[test]
fn closing_the_window_asks_about_unsaved_work() {
    fn close(h: &mut Window) -> bool {
        h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().events.push(egui::ViewportEvent::Close);
        h.step();
        let stays = h.output().viewport_output.values().any(|v| v.commands.contains(&egui::ViewportCommand::CancelClose));
        h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().events.clear();
        h.run_steps(3);
        !stays
    }
    let d = folder("close");
    let mut h = window();
    h.state_mut().open_path(&one_figure(&d));
    h.run_steps(3);
    assert!(close(&mut h), "a saved document closes at once");
    clear_points(&mut h);
    assert!(!close(&mut h));
    h.get_by_label(LOSES);
    h.get_by_role_and_label(Role::Button, "Discard work").click();
    let mut closed = false;
    for _ in 0..4 {
        h.step();
        closed |= h.output().viewport_output.values().any(|v| v.commands.contains(&egui::ViewportCommand::Close));
    }
    assert!(closed);
}

#[test]
fn several_figures_are_stepped_through_named_removed_and_saved() {
    let d = folder("figures");
    let mut h = window();
    h.state_mut().open_path(&three_figures(&d));
    h.run_steps(4);
    h.get_by_label("Figure 2 of 3");
    assert_eq!(points(&h), 2);
    shot(&mut h, "03-figures");
    press(&mut h, "Previous figure");
    h.get_by_label("Figure 1 of 3");
    assert_eq!((points(&h), h.state().w.image_name.as_str()), (1, "errorbar-tensile-cure.png"));
    clear_points(&mut h);
    press(&mut h, "Next figure");
    press(&mut h, "Next figure");
    h.get_by_label("Figure 3 of 3");
    assert!(h.state().w.is_dirty(), "the first figure's change is still unsaved");

    let name = h.get_by_role_and_label(Role::TextInput, "Name this figure");
    name.click();
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.event(egui::Event::Text("Cure".into()));
    h.run_steps(2);
    shot(&mut h, "04-name-taken");
    assert!(h.state().w.documents.figures.name_notice.is_some(), "another figure has that name");
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.event(egui::Event::Text("Strength".into()));
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(h.state().w.documents.figures.active_name(), Some("Strength"));

    press(&mut h, "Previous figure");
    press(&mut h, "\u{2715} Remove");
    h.get_by_label("Remove this figure?");
    driver::say_yes(&mut h);
    h.get_by_label("Figure 2 of 2");

    let to = d.join("saved.zip");
    answer(&mut h, &to);
    press(&mut h, "Save Project");
    settle(&mut h);
    assert_eq!(h.state().dialogs.last_offered.as_deref(), Some("project_Strength.zip"));
    let m = deserialize_multi_figure_zip(&std::fs::read(&to).unwrap(), &plottracer_app::clock::now()).unwrap();
    let got: Vec<_> = m.figures.iter().map(|f| (f.name.as_str(), f.project.datasets[0].get_count(), f.project.image_data_url == sample(f.project.image_file_name.as_deref().unwrap()))).collect();
    assert_eq!(got, [("Cure", 0, true), ("Strength", 0, true)]);
    assert_eq!(m.active_figure, 1.0);
}

#[test]
fn a_removed_or_renamed_figure_is_unsaved_work() {
    let d = folder("figure-list");
    let mut h = window();
    h.state_mut().open_path(&three_figures(&d));
    h.run_steps(3);
    assert!(!h.state().w.is_dirty());
    press(&mut h, "\u{2715} Remove");
    driver::say_yes(&mut h);
    h.get_by_label("Figure 2 of 2");
    assert!(h.state().w.is_dirty(), "the file still has the removed figure");

    h.state_mut().w.mark_clean();
    h.get_by_role_and_label(Role::TextInput, "Name this figure").click();
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.event(egui::Event::Text("Strength".into()));
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert!(h.state().w.is_dirty(), "the file still has the old name");
}

#[test]
fn a_new_figure_waits_beside_the_first_with_its_own_page() {
    use plottracer_app::figures::PageOrigin;
    let mut h = window();
    let page = |n: usize| PageOrigin { name: Some("paper.pdf".into()), page: n, page_transform: None };
    let picture = |name: &str| plottracer_app::raster::Raster::open(&repo().join("samples").join(name)).unwrap();
    // the PDF reader draws the pages; here its place is taken by two pictures
    let paper = plottracer_engine::project_save_inputs::SourceDocument { name: Some("paper.pdf".into()), bytes: b"%PDF-1.4 a paper".to_vec() };
    h.state_mut().w.open_source(std::sync::Arc::new(paper), picture("errorbar-tensile-cure.png"), page(1));
    h.run_steps(3);
    h.get_by_label("paper.pdf \u{b7} p.1");
    h.get_by_role_and_label(Role::Button, "+ Extract another graph");
    press(&mut h, "Capture figure");
    driver::say_yes(&mut h);
    assert!(h.state().w.is_dirty() || h.state().w.figure_captured);
    h.state_mut().w.commit();
    h.state_mut().w.another_figure(picture("bar-tensile-strength.png"), page(2));
    h.run_steps(3);
    h.get_by_label("Figure 2 of 2");
    h.get_by_label("paper.pdf \u{b7} p.2");
    assert!(h.state().w.is_dirty(), "the first figure is still unsaved");
    shot(&mut h, "10-another");
    press(&mut h, "Previous figure");
    h.get_by_label("paper.pdf \u{b7} p.1");
    assert!(h.state().w.figure_captured && h.state().w.documents.source.is_some());
}

#[test]
fn another_programs_project_is_chosen_from_when_it_holds_several_figures() {
    let d = folder("foreign");
    let cases = golden("engine_import_registry");
    let mut opened = 0;
    let mut picked = false;
    for (i, c) in cases.iter().filter(|c| c["fn"] == "identify").enumerate() {
        let Ok(bytes) = base64_to_bytes(c["input"][0].as_str().unwrap()) else { continue };
        let at = d.join(format!("{i}.bin"));
        std::fs::write(&at, bytes).unwrap();
        let mut h = window();
        answer(&mut h, &at);
        press(&mut h, "Open Project");
        settle(&mut h);
        let w = &h.state().w;
        if let Some(listed) = &w.documents.picker {
            if picked {
                continue;
            }
            let Some(first) = listed.figures().into_iter().find(|f| f.config_id.is_some()) else { continue };
            picked = true;
            h.get_by_label("Choose a figure to import");
            shot(&mut h, "05-picker");
            let row = h.query_all_by_role(Role::Button).find(|n| n.accesskit_node().label().is_some_and(|l| l.contains(&first.name))).expect("the figure is on the list");
            row.click();
            h.run_steps(2);
            settle(&mut h);
            assert!(h.state().w.documents.picker.is_none());
            assert!(h.state().w.session.is_calibrated() || h.state().w.error.is_some());
        } else if w.error.is_none() {
            assert!(w.session.is_calibrated());
            opened += 1;
        }
    }
    assert!(picked && opened > 5, "{picked} {opened}");
}

/// Another program's axis sets on one picture are the graphs of one figure.
#[test]
fn every_figure_of_another_programs_project_opens_at_once() {
    let d = folder("foreign-all");
    let (mut with_graphs, mut points) = (0, 0);
    for (i, c) in golden("engine_import_registry").iter().filter(|c| c["fn"] == "identify").enumerate() {
        let Ok(bytes) = base64_to_bytes(c["input"][0].as_str().unwrap()) else { continue };
        let at = d.join(format!("{i}.bin"));
        std::fs::write(&at, bytes).unwrap();
        let mut h = window();
        h.state_mut().open_path(&at);
        h.run_steps(3);
        let Some(listed) = h.state().w.documents.picker.clone() else { continue };
        let can = listed.figures().iter().filter(|f| f.config_id.is_some()).count();
        if can < 2 {
            assert!(h.query_by_label(&format!("Import all {can}")).is_none());
            continue;
        }
        press(&mut h, &format!("Import all {can}"));
        settle(&mut h);
        let w = &h.state().w;
        // some of these projects hold bytes that are no picture, which is said
        assert!(w.documents.picker.is_none() && w.error.as_ref().is_none_or(|e| e.starts_with("Can't open")), "{:?}", w.error);
        let figures = w.documents.figures.count();
        let graphs = w.graphs.list.len().max(1);
        // one that could not be opened is named
        assert!(figures > 1 || graphs > 1 || w.notice.is_some(), "{figures} {graphs}");
        if graphs > 1 {
            with_graphs += 1;
            points += (0..graphs).map(|i| w.graph_points(i)).sum::<usize>();
            shot(&mut h, "07-every-figure");
        }
    }
    assert!(with_graphs > 0 && points > 0, "{with_graphs} {points}");
}

fn golden(name: &str) -> Vec<Value> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(repo().join(format!("golden/data/{name}.json"))).unwrap()).unwrap();
    v["cases"].as_array().unwrap().clone()
}

/// What the TypeScript app saves after opening each of these projects (`golden/gen/app_documents.gen.ts`): what the
/// window saves must read the same.
#[test]
fn every_project_the_typescript_reads_saves_as_the_typescript_saves_it() {
    let d = folder("round-trip");
    let to = d.join("p.json");
    let mut h = window();
    let mut same = 0;
    let mut differ = Vec::new();
    for (i, c) in golden("app_documents").iter().enumerate() {
        let text = c["output"].as_str().unwrap();
        std::fs::write(&to, c["input"][0].to_string()).unwrap();
        h.state_mut().open_path(&to);
        let w = &h.state().w;
        assert!(w.session.is_calibrated(), "case {i}: {:?}", w.error);
        let bytes = w.project_to_save().unwrap_or_else(|e| panic!("case {i}: {e}")).bytes().unwrap();
        // for reading them back with the TypeScript
        if let Some(keep) = std::env::var_os("PLOTTRACER_KEEP_SAVED") {
            std::fs::write(Path::new(&keep).join(format!("{i}.zip")), &bytes).unwrap();
            std::fs::write(Path::new(&keep).join(format!("{i}.json")), text).unwrap();
        }
        let back = deserialize_project_zip(&bytes, &plottracer_app::clock::now()).unwrap();
        let measures = plottracer_engine::project_file::Measures { measurements: back.measurements.clone(), scale: back.measure_scale.clone() };
        let again = plottracer_engine::project_file::serialize_project(&back, &back.image_data_url, back.image_file_name.as_deref(), Some(&measures), Some(&back.provenance), None, None).unwrap();
        let mut got: Value = serde_json::from_str(&again.to_json().stringify()).unwrap();
        let mut want: Value = serde_json::from_str(text).unwrap();
        for m in want.get_mut("measurements").and_then(Value::as_array_mut).into_iter().flatten().filter_map(Value::as_object_mut) {
            // absent and false say the same
            if m.get("closed") == Some(&json!(false)) {
                m.remove("closed");
            }
        }
        for v in [&mut got, &mut want] {
            let o = v.as_object_mut().unwrap();
            o.remove("savedAt");
            o.remove("appVersion");
        }
        if got == want {
            same += 1;
        } else {
            differ.push(format!("case {i}: {}", difference("", &want, &got)));
        }
    }
    assert!(differ.is_empty(), "{} the same, {} not:\n{}", same, differ.len(), differ.iter().take(12).cloned().collect::<Vec<_>>().join("\n"));
    assert!(same > 300, "{same}");
}

fn difference(at: &str, a: &Value, b: &Value) -> String {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            let keys: std::collections::BTreeSet<_> = x.keys().chain(y.keys()).collect();
            keys.into_iter().filter(|k| x.get(*k) != y.get(*k)).map(|k| difference(&format!("{at}.{k}"), x.get(k).unwrap_or(&Value::Null), y.get(k).unwrap_or(&Value::Null))).collect::<Vec<_>>().join("; ")
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            x.iter().zip(y).enumerate().filter(|(_, (p, q))| p != q).map(|(i, (p, q))| difference(&format!("{at}[{i}]"), p, q)).collect::<Vec<_>>().join("; ")
        }
        _ => format!("{at}: {a} became {b}"),
    }
}

#[test]
fn every_export_format_is_written_from_the_menu() {
    let d = folder("export");
    let mut h = window();
    h.state_mut().open_path(&one_figure(&d));
    h.run_steps(3);
    clear_and_undo(&mut h);
    press(&mut h, "Export");
    shot(&mut h, "06-export-menu");
    for (row, ext) in [("CSV (.csv)", "csv"), ("TSV (.tsv)", "tsv"), ("JSON (.json)", "json"), ("OpenDocument (.ods)", "ods"), ("Excel (.xlsx)", "xlsx"), ("LaTeX table (.tex)", "tex"), ("MATLAB (.m)", "m"), ("Python (.py)", "py"), ("R (.R)", "R")] {
        if h.query_by_role_and_label(Role::Button, row).is_none() {
            press(&mut h, "Export");
        }
        let to = d.join(format!("out.{ext}"));
        answer(&mut h, &to);
        press(&mut h, row);
        assert!(h.query_by_role_and_label(Role::Button, row).is_none(), "the menu closes after {row}");
        settle(&mut h);
        assert_eq!(h.state().w.error, None);
        assert_eq!(h.state().dialogs.last_offered.as_deref(), Some(format!("cure.{ext}").as_str()));
        assert!(std::fs::metadata(&to).unwrap().len() > 20, "{row}");
    }
    assert!(!h.state().w.is_dirty(), "an exported document is not unsaved work");
    let csv = std::fs::read_to_string(d.join("out.csv")).unwrap();
    assert!(csv.contains("7.5") && csv.contains("distance") && csv.contains("mm"), "{csv}");
    assert!(std::fs::read(d.join("out.xlsx")).unwrap().starts_with(b"PK"));
}

/// Leaves the document unsaved with all its points.
fn clear_and_undo(h: &mut Window) {
    clear_points(h);
    chord(h, egui::Modifiers::COMMAND, egui::Key::Z);
    assert!(points(h) > 0 && h.state().w.is_dirty());
}

fn copied(h: &mut Window, label: &str) -> String {
    h.get_by_role_and_label(Role::Button, label).click();
    for _ in 0..4 {
        h.step();
        for c in &h.output().platform_output.commands {
            if let egui::OutputCommand::CopyText(t) = c {
                return t.clone();
            }
        }
    }
    panic!("nothing was copied");
}

#[test]
fn an_export_is_copied_as_the_menu_and_the_settings_say() {
    let d = folder("copy");
    let mut h = window();
    h.state_mut().open_path(&one_figure(&d));
    h.run_steps(3);
    clear_and_undo(&mut h);
    press(&mut h, "Export");
    let short = copied(&mut h, "Copy CSV to the clipboard");
    h.run_steps(1);
    h.get_by_role_and_label(Role::Button, "Copied to clipboard");
    h.get_by_role_and_label(Role::Button, "TSV (.tsv)");
    assert!(h.state().w.is_dirty(), "a copy is not a save");
    h.get_by_role_and_label(Role::CheckBox, "Full precision").click();
    h.run_steps(3);
    assert_eq!(h.state().export_menu.full_precision, Some(true));
    std::thread::sleep(std::time::Duration::from_millis(1600));
    h.run_steps(2);
    let full = copied(&mut h, "Copy CSV to the clipboard");
    assert_ne!(short, full);
    h.state_mut().settings.now.decimal_comma = true;
    h.run_steps(2);
    h.get_by_label("CSV and TSV: decimal comma, and ; between CSV fields (Settings).");
    std::thread::sleep(std::time::Duration::from_millis(1600));
    h.run_steps(2);
    let comma = copied(&mut h, "Copy CSV to the clipboard");
    assert!(comma.contains("7,5") && comma.contains(';'), "{comma}");
}

#[test]
fn the_active_series_or_all_of_them_are_exported() {
    let d = folder("scope");
    let mut h = window();
    h.state_mut().open_path(&one_figure(&d));
    h.state_mut().w.session.add_dataset(None);
    h.run_steps(3);
    press(&mut h, "All series");
    shot(&mut h, "07-scope");
    press(&mut h, "Export");
    assert!(h.state().w.export_all);
    let all = copied(&mut h, "Copy TSV to the clipboard");
    assert!(all.contains("cure"), "{all}");
    press(&mut h, "Active");
    if h.query_by_role_and_label(Role::Button, "TSV (.tsv)").is_none() {
        press(&mut h, "Export");
    }
    std::thread::sleep(std::time::Duration::from_millis(1600));
    h.run_steps(2);
    let active = copied(&mut h, "Copy TSV to the clipboard");
    assert!(!active.contains("cure"), "{active}");
}

#[test]
fn rows_at_common_x_values_are_picked_in_the_export_menu() {
    let d = folder("common-x");
    let two = json!({
        "plotTracerProject": 1, "image": { "dataURL": sample("errorbar-tensile-cure.png"), "fileName": "cure.png" },
        "plotData": { "version": [4, 2], "axesColl": plot_data(&[])["axesColl"], "measurementColl": [], "datasetColl": [
            { "name": "A", "axesName": "XY", "colorRGB": [200, 0, 0, 255], "data": [{ "x": 100, "y": 400 }, { "x": 300, "y": 200 }] },
            { "name": "B", "axesName": "XY", "colorRGB": [0, 0, 200, 255], "data": [{ "x": 200, "y": 400 }, { "x": 400, "y": 250 }] }] }
    });
    let at = d.join("two.json");
    std::fs::write(&at, two.to_string()).unwrap();
    let mut h = window();
    h.state_mut().open_path(&at);
    h.run_steps(3);
    h.state_mut().w.export_all = false;
    press(&mut h, "Export");
    let pick = |h: &mut Window, name: &str| {
        h.get_by_role_and_label(Role::RadioButton, name).click();
        h.run_steps(3);
        std::thread::sleep(std::time::Duration::from_millis(1600));
        h.run_steps(2);
    };
    pick(&mut h, "the X values of every series");
    assert_eq!(copied(&mut h, "Copy CSV to the clipboard").replace('\r', "").trim_end(), "X,A Y\n0,0\n5,66.7");
    h.get_by_label_contains("Export is set to Active");
    h.state_mut().w.export_all = true;
    h.run_steps(2);
    pick(&mut h, "the X values of every series");
    shot(&mut h, "08-common-x");
    assert_eq!(copied(&mut h, "Copy CSV to the clipboard").replace('\r', "").trim_end(), "X,A Y,B Y\n0,0,\n2.5,33.3,0\n5,66.7,25\n7.5,,50");
    pick(&mut h, "the X values of \u{201c}A\u{201d}");
    assert_eq!(copied(&mut h, "Copy CSV to the clipboard").lines().count(), 3);
    // the step is typed, and typing it picks it
    let field = h.get_by_role_and_label(Role::TextInput, "Step between X values");
    field.click();
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(1);
    h.get_by_role_and_label(Role::TextInput, "Step between X values").type_text("2");
    h.run_steps(3);
    std::thread::sleep(std::time::Duration::from_millis(1600));
    h.run_steps(2);
    assert_eq!(copied(&mut h, "Copy CSV to the clipboard").replace('\r', "").trim_end(), "X,A Y,B Y\n0,0,\n2,26.7,\n4,53.3,15\n6,,35");
    // the points themselves are in no file yet
    egui::Popup::close_all(&h.ctx);
    h.run_steps(2);
    clear_and_undo(&mut h);
    assert!(h.state().w.is_dirty());
    press(&mut h, "Export");
    let to = d.join("table.csv");
    answer(&mut h, &to);
    press(&mut h, "CSV (.csv)");
    settle(&mut h);
    assert!(to.exists() && h.state().w.is_dirty(), "a table read off the points is not the work saved");
    // the shortcut writes the active series' rows also where another became it after the menu was closed
    h.state_mut().w.export_x = plottracer_engine::common_x::XValues::Series(0);
    h.state_mut().w.session.set_active_dataset(1);
    answer(&mut h, &to);
    h.key_press_modifiers(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::S);
    settle(&mut h);
    let wrote = std::fs::read_to_string(&to).unwrap();
    assert!(wrote.contains("2.5,33.3,0") && !wrote.contains("5,66.7,25"), "{wrote}");
    // the next project has rows of its own to choose
    h.state_mut().w.mark_clean();
    h.state_mut().open_path(&at);
    h.run_steps(3);
    assert_eq!(h.state().w.export_x, plottracer_engine::common_x::XValues::Recorded);
}

#[test]
fn the_menu_and_the_shortcut_name_what_a_common_x_table_leaves_out() {
    let d = folder("common-x-left-out");
    let loop_and_line = json!({
        "plotTracerProject": 1, "image": { "dataURL": sample("errorbar-tensile-cure.png"), "fileName": "cure.png" },
        "plotData": { "version": [4, 2], "axesColl": plot_data(&[])["axesColl"], "measurementColl": [], "datasetColl": [
            { "name": "A", "axesName": "XY", "colorRGB": [200, 0, 0, 255], "data": [{ "x": 100, "y": 400 }, { "x": 300, "y": 200 }] },
            { "name": "Loop", "axesName": "XY", "colorRGB": [0, 0, 200, 255], "data": [{ "x": 100, "y": 400 }, { "x": 200, "y": 350 }, { "x": 300, "y": 200 }, { "x": 220, "y": 220 }, { "x": 120, "y": 380 }] }] }
    });
    let at = d.join("loop.json");
    std::fs::write(&at, loop_and_line.to_string()).unwrap();
    let mut h = window();
    h.state_mut().open_path(&at);
    h.run_steps(3);
    h.state_mut().w.export_all = true;
    press(&mut h, "Export");
    h.get_by_role_and_label(Role::RadioButton, "the X values of every series").click();
    h.run_steps(3);
    h.get_by_label_contains("\u{201c}Loop\u{201d} has several Y at one X");
    egui::Popup::close_all(&h.ctx);
    h.run_steps(2);
    let to = d.join("table.csv");
    answer(&mut h, &to);
    h.key_press_modifiers(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::S);
    settle(&mut h);
    assert!(to.exists() && h.state().w.error.as_ref().is_some_and(|e| e.contains("Loop")), "{:?}", h.state().w.error);
}

#[test]
fn exporting_before_calibrating_says_what_is_missing() {
    let mut h = window();
    h.state_mut().open_path(&repo().join("samples/errorbar-tensile-cure.png"));
    h.run_steps(3);
    press(&mut h, "Export");
    press(&mut h, "CSV (.csv)");
    settle(&mut h);
    h.get_by_label("Calibrate the axes before exporting data.");
}

#[test]
fn the_figure_is_saved_as_a_picture_without_what_floats_over_it() {
    let d = folder("picture");
    let mut h = window();
    h.state_mut().open_path(&one_figure(&d));
    h.run_steps(3);
    clear_and_undo(&mut h);
    let to = d.join("fig.png");
    answer(&mut h, &to);
    press(&mut h, "Export");
    press(&mut h, "PNG image (.png)");
    settle(&mut h);
    assert_eq!(h.state().w.error, None);
    assert_eq!(h.state().dialogs.last_offered.as_deref(), Some("cure-annotated.png"));
    let img = image::open(&to).unwrap().to_rgba8();
    let out = repo().join("target/screenshots/documents-08-snapshot.png");
    std::fs::copy(&to, out).unwrap();
    assert!(img.width() > 600 && img.height() > 600);
    assert!(h.state().w.is_dirty(), "a picture is not the data");
    h.get_by_label("Calibration");
}

fn paste(h: &mut Window, e: egui::Event) {
    h.event(e);
    h.run_steps(3);
    settle(h);
}

#[test]
fn a_picture_or_a_copied_file_is_pasted() {
    let d = folder("paste");
    let mut h = window();
    let img = egui::ColorImage::filled([40, 30], egui::Color32::RED);
    paste(&mut h, egui::Event::PasteImage(std::sync::Arc::new(img)));
    let i = h.state().w.image.clone().unwrap();
    assert_eq!((i.width, i.height, &i.rgba[..4]), (40, 30, &[255, 0, 0, 255][..]));
    let file = one_figure(&d);
    paste(&mut h, egui::Event::Paste(format!("file://{}", file.display())));
    assert_eq!(points(&h), 3);
    paste(&mut h, egui::Event::Paste("only words".into()));
    assert_eq!((points(&h), h.state().w.error.clone()), (3, None));
}

#[derive(Debug)]
struct Dropped(PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}

#[test]
fn a_dropped_file_is_told_by_what_it_holds() {
    let d = folder("drop");
    let mut h = window();
    let picture = d.join("no-extension");
    std::fs::copy(repo().join("samples/scatter-crosslink-modulus.png"), &picture).unwrap();
    let words = d.join("words.png");
    std::fs::write(&words, "only words").unwrap();
    let drop = |h: &mut Window, p: &Path| {
        h.input_mut().dropped_files.push(std::sync::Arc::new(Dropped(p.to_path_buf())));
        h.run_steps(2);
        settle(h);
    };
    drop(&mut h, &one_figure(&d));
    assert_eq!(points(&h), 3);
    drop(&mut h, &picture);
    assert_eq!((points(&h), h.state().w.image_name.as_str()), (0, "no-extension"));
    drop(&mut h, &words);
    h.get_by_label("Can't open \"words.png\" - PlotTracer reads PNG, JPG, GIF, BMP, WEBP, SVG, PDF, TIFF, JPEG 2000.");
    assert_eq!(h.state().w.image_name, "no-extension", "what was open stays");
    h.input_mut().hovered_files.push(Default::default());
    h.step();
    shot(&mut h, "09-drop-hint");
}

/// The name typed over: work that is not saved, with every point still there.
fn unsaved(h: &mut Window) {
    h.state_mut().w.session.rename_dataset(0, "Renamed");
    h.state_mut().w.commit();
    assert!(h.state().w.is_dirty());
}

fn red_picture() -> egui::Event {
    egui::Event::PasteImage(std::sync::Arc::new(egui::ColorImage::filled([40, 30], egui::Color32::RED)))
}

/// A figure with unsaved work, and a picture pasted over it.
fn pasted_over_work(d: &Path) -> Window<'static> {
    let mut h = window();
    h.state_mut().open_path(&one_figure(d));
    h.run_steps(3);
    unsaved(&mut h);
    paste(&mut h, red_picture());
    h
}

#[test]
fn a_picture_pasted_over_unsaved_work_can_stand_beside_it() {
    let d = folder("keep-both");
    let mut h = pasted_over_work(&d);
    h.get_by_label("Discard unsaved work?");
    shot(&mut h, "10-paste-over-work");
    press(&mut h, "Keep both");
    settle(&mut h);
    h.get_by_label("Figure 2 of 2");
    assert_eq!((h.state().w.image.as_ref().unwrap().width, points(&h)), (40, 0));
    assert!(h.state().w.is_dirty(), "the first figure's work is as unsaved as it was");
    shot(&mut h, "11-kept-both");
    press(&mut h, "Previous figure");
    assert_eq!((points(&h), h.state().w.image_name.as_str()), (3, "cure.png"));
    press(&mut h, "Next figure");
    assert_eq!(h.state().w.image.as_ref().unwrap().width, 40);
}

#[test]
fn a_picture_pasted_over_unsaved_work_can_replace_it_or_be_refused() {
    let d = folder("paste-over");
    let mut h = pasted_over_work(&d);
    press(&mut h, "Cancel");
    settle(&mut h);
    assert_eq!((points(&h), h.state().w.documents.figures.count()), (3, 1));
    paste(&mut h, red_picture());
    press(&mut h, "Discard work");
    settle(&mut h);
    assert_eq!((h.state().w.image.as_ref().unwrap().width, points(&h), h.state().w.documents.figures.count()), (40, 0, 1));
}

#[test]
fn a_picture_file_stands_beside_the_work_and_a_project_is_not_offered_to() {
    let d = folder("keep-both-file");
    let mut h = window();
    let project = one_figure(&d);
    h.state_mut().open_path(&project);
    h.run_steps(3);
    unsaved(&mut h);
    paste(&mut h, egui::Event::Paste(format!("file://{}", project.display())));
    h.get_by_label("Discard unsaved work?");
    assert!(h.query_by_role_and_label(Role::Button, "Keep both").is_none(), "a project replaces what is open");
    press(&mut h, "Cancel");
    let picture = repo().join("samples/scatter-crosslink-modulus.png");
    paste(&mut h, egui::Event::Paste(format!("file://{}", picture.display())));
    press(&mut h, "Keep both");
    settle(&mut h);
    h.get_by_label("Figure 2 of 2");
    assert_eq!(h.state().w.image_name, "scatter-crosslink-modulus.png");
    // a choice made once is not made for the next file
    paste(&mut h, egui::Event::Paste(format!("file://{}", picture.display())));
    press(&mut h, "Discard work");
    settle(&mut h);
    assert_eq!(h.state().w.documents.figures.count(), 1);
}

/// Named as a picture and a project within: "Keep both" must not cost the work.
#[test]
fn a_project_under_a_pictures_name_asks_again_before_it_replaces_the_work() {
    let d = folder("keep-both-misnamed");
    let mut h = window();
    let project = one_figure(&d);
    h.state_mut().open_path(&project);
    h.run_steps(3);
    clear_points(&mut h);
    let misnamed = d.join("figure.png");
    std::fs::copy(&project, &misnamed).unwrap();
    paste(&mut h, egui::Event::Paste(format!("file://{}", misnamed.display())));
    press(&mut h, "Keep both");
    settle(&mut h);
    assert_eq!(points(&h), 0, "the work still stands");
    assert!(h.state().w.is_dirty());
    h.get_by_label("Discard unsaved work?");
    assert!(h.query_by_role_and_label(Role::Button, "Keep both").is_none());
}

#[test]
fn closing_leaves_an_empty_window_and_asks_first_about_unsaved_work() {
    let d = folder("close-figure");
    let mut h = window();
    assert!(h.get_by_role_and_label(Role::Button, "Close").accesskit_node().is_disabled(), "nothing to close yet");
    h.state_mut().open_path(&three_figures(&d));
    h.run_steps(3);
    shot(&mut h, "12-close");
    press(&mut h, "Close");
    settle(&mut h);
    let w = &h.state().w;
    assert!(w.image.is_none() && !w.is_dirty() && w.documents.figures.count() == 1 && !w.session.is_calibrated());
    h.get_by_label("Open an image to start digitizing");
    shot(&mut h, "13-closed");

    h.state_mut().open_path(&one_figure(&d));
    h.run_steps(3);
    clear_points(&mut h);
    chord(&mut h, egui::Modifiers::COMMAND, egui::Key::W);
    settle(&mut h);
    h.get_by_label(LOSES);

    assert!(h.query_by_role_and_label(Role::Button, "Keep both").is_none());
    press(&mut h, "Cancel");
    assert!(h.state().w.image.is_some());
    press(&mut h, "Close");
    press(&mut h, "Discard work");
    settle(&mut h);
    assert!(h.state().w.image.is_none() && !h.state().w.is_dirty());
}

#[test]
fn ctrl_w_in_a_text_box_does_not_close_the_figure() {
    let d = folder("ctrl-w");
    let mut h = window();
    h.state_mut().open_path(&three_figures(&d));
    h.run_steps(3);
    h.get_by_role_and_label(Role::TextInput, "Name this figure").click();
    h.run_steps(2);
    assert!(h.ctx.egui_wants_keyboard_input(), "the name is being typed");
    chord(&mut h, egui::Modifiers::COMMAND, egui::Key::W);
    settle(&mut h);
    assert!(h.state().w.image.is_some());
}

#[test]
fn a_pdf_opened_over_unsaved_work_stands_beside_it_with_its_pages() {
    let d = folder("keep-both-pdf");
    let mut h = window();
    h.state_mut().open_path(&one_figure(&d));
    h.run_steps(3);
    unsaved(&mut h);
    let pdf = repo().join("samples/multipage-figures.pdf");
    paste(&mut h, egui::Event::Paste(format!("file://{}", pdf.display())));
    press(&mut h, "Keep both");
    settle(&mut h);
    h.get_by_label("Figure 2 of 2");
    let w = &h.state().w;
    assert!(w.documents.source.is_some() && w.documents.pager.is_some(), "its pages can be turned");
    press(&mut h, "Previous figure");
    assert_eq!(points(&h), 3);
    assert!(h.state().w.documents.source.is_none(), "the first figure did not come from that document");
}

/// Two papers: each figure keeps its own, also through a saved project.
#[test]
fn two_figures_from_two_pdfs_keep_each_its_own_pdf_through_save_and_open() {
    let d = folder("two-pdfs");
    let samples = repo().join("samples");
    let (one, two) = (d.join("one.pdf"), d.join("two.pdf"));
    std::fs::copy(samples.join("multipage-figures.pdf"), &one).unwrap();
    let mut other = std::fs::read(samples.join("multipage-figures.pdf")).unwrap();
    other.extend_from_slice(b"\n% another paper\n");
    std::fs::write(&two, &other).unwrap();
    let calibrated = |h: &mut Window| {
        press(h, "Capture figure");
        driver::say_yes(h);
        let w = &mut h.state_mut().w;
        for (at, value) in [((50.0, 250.0), "0"), ((350.0, 250.0), "10"), ((50.0, 250.0), "0"), ((50.0, 50.0), "100")] {
            if w.session.get_pending_pixel().is_none() {
                w.canvas_click(at.0, at.1);
            }
            w.value_inputs[0] = value.into();
            w.confirm_value();
        }
        w.run_calibration();
        assert!(w.session.is_calibrated(), "{:?}", w.session.get_calibration_error());
    };
    let mut h = window();
    h.state_mut().open_path(&one);
    h.run_steps(3);
    calibrated(&mut h);
    paste(&mut h, egui::Event::Paste(format!("file://{}", two.display())));
    press(&mut h, "Keep both");
    settle(&mut h);
    calibrated(&mut h);
    let to = d.join("saved.zip");
    answer(&mut h, &to);
    press(&mut h, "Save Project");
    settle(&mut h);
    assert!(to.is_file(), "{:?}", h.state().w.error);
    let mut again = window();
    again.state_mut().open_path(&to);
    again.run_steps(3);
    let name = |h: &Window| h.state().w.documents.source.as_ref().map(|s| (s.name.clone().unwrap(), s.bytes.len()));
    assert_eq!(name(&again), Some(("two.pdf".into(), other.len())));
    press(&mut again, "Previous figure");
    assert_eq!(name(&again), Some(("one.pdf".into(), other.len() - 17)));
}

/// Closing the figure of a round ends the game: no timer and no grade over an empty window.
#[test]
fn close_during_the_trace_challenge_ends_the_round() {
    let mut h = window();
    h.state_mut().w.start_challenge();
    h.run_steps(3);
    h.state_mut().w.begin_challenge();
    h.run_steps(3);
    assert!(h.state().w.challenge.phase.is_some() && h.state().w.image.is_some());
    press(&mut h, "Close");
    settle(&mut h);
    assert!(h.state().w.challenge.phase.is_none() && h.state().w.image.is_none());
}
