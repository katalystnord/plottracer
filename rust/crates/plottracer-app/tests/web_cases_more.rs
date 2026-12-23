//! Today's cases for the categories' names, what a type starts from, a game's tools, and several figures of one document.
mod driver;
mod web;
use driver::*;
use egui::accesskit::Role;
use egui::Key;
use egui_kittest::kittest::{NodeT, Queryable};
use web::folder;

#[test]
fn a_cell_picks_the_series_it_stands_in() {
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.tap(250.0, 175.0);
    a.press("+ Add");
    a.tap(370.0, 140.0);
    let at = a.cell_at("Series 1 X", 0);
    a.press_at(at, 1);
    assert_eq!((a.w().session.get_active_dataset_index(), a.w().active_point), (0, Some(0)));
    a.key(Key::ArrowRight);
    assert!(a.points()[0].0 > 20.0, "it was the first series' point that moved: {:?}", a.points());
    assert_eq!(a.w().session.get_active_dataset_index(), 0);
}

#[test]
fn a_category_s_name_is_there_for_the_next_series_and_in_the_file() {
    let at = folder("category-names").join("b.csv");
    let mut a = App::web("Bar");
    a.calibrate_bars(4);
    a.pull((400.0, 400.0), (450.0, 250.0));
    a.type_cell("Category", 3, "Ramie, dry");
    a.press("+ Add");
    a.pull((400.0, 400.0), (450.0, 200.0));
    assert_eq!(a.sheet().cell(3, 1).text, "Ramie, dry");
    a.export("CSV (.csv)", &at);
    assert!(std::fs::read_to_string(at).unwrap().contains("\"Ramie, dry\""));
}

#[test]
fn a_map_starts_at_the_bottom_left_and_a_recorder_at_a_week() {
    let on = |a: &App, n: &str| a.0.query_all_by_role_and_label(Role::RadioButton, n).next().unwrap_or_else(|| panic!("no choice {n:?}")).accesskit_node().toggled() == Some(egui::accesskit::Toggled::True);
    let a = App::web("Map");
    assert!(on(&a, "Bottom left") && !on(&a, "Top left"));
    let mut a = App::web("XY");
    a.pick_type("XY", "Circular Chart Recorder");
    assert!(on(&a, "1 week (7 days)") && !on(&a, "1 day (24 hours)"));
}

#[test]
fn a_game_is_played_by_hand_and_the_tools_come_back_after_it() {
    let dir = folder("game");
    let mut a = App::web_empty();
    a.0.state_mut().use_config_dir(dir);
    a.press("Help (F1)");
    a.press("Take The Trace Challenge");
    a.press("Start the challenge");
    for t in ["Auto-extract all series", "Find lines", "Colour trace", "Fill a region", "Follow guide points"] {
        assert!(a.greyed(t), "{t}");
    }
    let mut a = App::web("XY");
    a.calibrate_standard();
    for t in ["Auto-extract all series", "Find lines", "Colour trace", "Fill a region", "Follow guide points"] {
        assert!(!a.greyed(t), "{t}");
    }
}

#[test]
fn figures_taken_from_the_pages_of_one_document_are_saved_together() {
    let at = folder("pages").join("p.zip");
    let mut a = App::web_uncaptured("XY", &repo().join("samples/multipage-figures.pdf"));
    a.press("Next PDF page");
    a.until("the second page", |a| a.has("Page 2 / 3"));
    a.capture();
    a.calibrate_standard();
    a.tap(250.0, 175.0);
    a.save_to(&at);
    a.press("+ Extract another graph");
    a.settle();
    a.capture();
    a.calibrate_standard();
    a.tap(250.0, 175.0);
    a.tap(300.0, 150.0);
    a.assert_says("Figure 2 of 2");
    a.save_to(&at);
    let mut b = App::web_empty();
    b.reopen(&at);
    b.assert_says("Figure 2 of 2");
    assert_eq!(b.points().len(), 2);
    b.press("Previous figure");
    assert_eq!(b.points().len(), 1);
    b.assert_row(0, &[5.0, 5.0]);
    b.assert_says("p.2");
}

/// With the readers that come with the program.
fn with_models(a: &mut App) {
    a.0.state_mut().use_models(plottracer_models::Models::new(plottracer_models::reader::ModelDirs::find(), None));
}

#[test]
fn a_histogram_s_axes_are_detected_from_its_picture() {
    let mut a = App::web_uncaptured("Histogram", &repo().join("samples/histogram-pore-size.png"));
    with_models(&mut a);
    a.capture();
    a.press("Automatic axis detection");
    a.until("the axes", |a| a.w().session.get_placed_points().has("y2"));
    let got: Vec<String> = ["x1", "x2", "y1", "y2"].iter().map(|k| a.w().session.get_placed_points().get(k).unwrap().values.join(",")).collect();
    assert_eq!(got, ["0", "100", "0", "60"]);
    a.calibrate();
}

#[test]
fn a_new_picture_brings_its_own_suggestion_and_a_spider_chart_none() {
    let mut a = App::web_empty();
    with_models(&mut a);
    let mut n = 0;
    let mut open = |a: &mut App, file: &str| {
        a.open_by("Open Image", &repo().join(format!("samples/{file}.png")));
        n += 1;
        a.until("the classifiers", |a| a.w().suggestion.answered >= n);
        (a.w().suggestion.shown.clone(), a.w().config_id.clone())
    };
    let bar = (Some("bar".to_string()), "bar".to_string());
    assert_eq!(open(&mut a, "bar-tensile-strength"), bar);
    let pie = (Some("pie".to_string()), "pie".to_string());
    assert_eq!(open(&mut a, "pie-filler-composition"), pie);
    let spider = std::fs::read_dir(repo().join("samples")).unwrap().filter_map(|f| f.ok()?.file_name().into_string().ok()).find(|f| f.starts_with("spider") && f.ends_with(".png")).unwrap();
    assert_eq!(open(&mut a, spider.trim_end_matches(".png")), (None, "pie".to_string()), "nothing named, and the type stays");
}

/// The answer comes some time after the picture: what the person did meanwhile stands.
#[test]
fn a_suggestion_changes_no_type_picked_or_figure_begun_while_it_was_thought_of() {
    for begun in [false, true] {
        let mut a = App::web_empty();
        with_models(&mut a);
        a.0.state_mut().open_path(&repo().join("samples/pie-filler-composition.png"));
        while a.w().image.is_none() {
            a.0.step();
        }
        // no frame in between: the answer is taken in the next one at the earliest
        let w = &mut a.0.state_mut().w;
        if begun {
            w.capture_figure();
            w.session.set_data_area(plottracer_engine::data_area::DataArea { x: 60.0, y: 60.0, width: 300.0, height: 300.0 });
            w.canvas_click(60.0, 360.0);
            w.value_inputs[0] = "0".into();
            w.confirm_value();
            assert!(!w.session.get_placed_points().0.is_empty());
        } else {
            // the type it has already, picked all the same
            w.request_type("xy");
        }
        a.until("the classifiers", |a| a.w().suggestion.answered >= 1);
        assert_eq!((a.w().suggestion.shown.as_deref(), a.w().config_id.as_str()), (Some("pie"), "xy"), "{begun}");
    }
}
