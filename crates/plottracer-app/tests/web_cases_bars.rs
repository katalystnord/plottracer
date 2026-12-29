//! Today's cases for the bar family, the box plot and the candlestick.
mod driver;
mod web;
use driver::*;
use egui::accesskit::Role;
use egui::Key;
use egui_kittest::kittest::Queryable;
use plottracer_app::workspace::Workspace;

const SHARED: &str = "Common origin - X1 & Y1 are the same point";

fn placed(w: &Workspace, key: &str) -> bool {
    w.session.get_placed_points().has(key)
}

#[test]
fn a_bar_is_dragged_corner_to_corner_after_a_walk_over_two_axes() {
    let mut a = App::web("Bar");
    a.mark_area((100.0, 100.0), (500.0, 400.0));
    a.assert_says("1/4 - P1");
    a.tap(300.0, 400.0);
    a.say("0");
    a.tap(300.0, 100.0);
    a.say("10");
    a.assert_says("3/4 - Cat 1");
    a.assert_says("Click where the FIRST category's tick mark meets the axis line");
    assert_eq!(a.count(Role::CheckBox, SHARED), 0, "a bar chart shares no corner");
    assert!(!placed(a.w(), "c1"));
    a.tap(150.0, 400.0);
    a.assert_says("Click where the LAST category's tick mark meets the axis line");
    a.tap(450.0, 400.0);
    a.say("4");
    a.assert_says("Categories: next, after Calibrate");
    assert!(!a.shows("Mark categories"));
    a.calibrate();
    a.assert_says("4 categories");
    a.points_tool();
    for words in ["opposite corner", "ark both", "width"] {
        a.assert_says(words);
    }
    a.assert_silent("nywhere on the image");
    a.pull((300.0, 400.0), (300.0, 250.0));
    a.assert_number_in(2, 2, 5.0);
}

#[test]
fn the_card_walks_from_calibrating_to_the_categories_to_done() {
    let mut a = App::web("Bar");
    a.mark_area((100.0, 100.0), (500.0, 400.0));
    a.tap(300.0, 400.0);
    a.say("0");
    a.tap(300.0, 100.0);
    a.say("10");
    a.category_ticks((100.0, 400.0), (500.0, 400.0), 4);
    a.calibrate();
    assert!(a.shows("Fold calibration") && a.shows("Mark categories"));
    a.assert_says("Calibrated \u{2713}");
    let (end, reset) = (a.label_at("Mark categories"), a.label_at("Reset calibration"));
    assert!((end.y - reset.y).abs() <= 4.0 && end.x < reset.x);
    for gone in ["P1", "P2"] {
        assert!(!a.shows(gone), "{gone}");
    }
    a.assert_silent("Horizontal bars");
    a.assert_silent("next, after Calibrate");
    a.press("Fold calibration");
    a.assert_says("4 categories");
    assert!(a.shows("Mark categories"));
    a.press("Mark categories");
    a.assert_says("Categories marked \u{2713}");
    a.assert_silent("4 categories");
    assert!(!a.shows("Mark categories"));
    assert_ne!(a.mode(), plottracer_engine::tool_mode::ToolMode::Calibrate);
    // unfolded, the finished card shows both stages
    a.press("Unfold calibration");
    assert!(a.shows("P1"));
}

#[test]
fn a_bar_taken_back_leaves_the_next_drag_a_bar() {
    let mut a = App::web("Bar");
    a.calibrate_bars(4);
    a.pull((300.0, 400.0), (300.0, 250.0));
    a.press("Error bars (add to a traced series)");
    let name = a.0.get_by_role_and_label(Role::TextInput, "Name").rect().center();
    a.press_at(name, 1);
    a.enter("SD");
    a.pull((300.0, 250.0), (300.0, 230.0));
    a.points_tool();
    a.pull((400.0, 400.0), (400.0, 200.0));
    a.assert_number_in(3, 2, 6.67);
    a.key(Key::Delete);
    assert_eq!(a.sheet().cell(3, 2).text, "-");
    a.assert_says("Opposite corner");
    a.assert_silent("SD of");
    a.tap(400.0, 200.0);
    a.assert_number_in(3, 2, 6.67);
}

/// 3.5: the same for a bar, whose value is an end of it and not a point of its own.
#[test]
fn a_bar_s_error_typed_in_the_table_moves_its_cap() {
    let mut a = App::web("Bar");
    a.calibrate_bars(4);
    a.pull((300.0, 400.0), (300.0, 250.0));
    a.press("Error bars (add to a traced series)");
    let name = a.0.get_by_role_and_label(Role::TextInput, "Name").rect().center();
    a.press_at(name, 1);
    a.enter("SD");
    a.pull((300.0, 250.0), (300.0, 230.0));
    let value = a.sheet().cell(2, 2).text.clone();
    let upper = a.sheet().columns.iter().position(|c| c.title.contains("SD upper")).unwrap();
    a.type_cell("Series 1 SD upper", 2, "8");
    a.assert_number_in(2, upper, 8.0);
    assert_eq!(a.sheet().cell(2, 2).text, value, "the bar moved");
    a.shot("bar-error-typed");
    // no upper end stands under its bar
    a.type_cell("Series 1 SD upper", 2, "1");
    a.assert_number_in(2, upper, 8.0);
}

/// The `yerr` form counts from the bar's own value, whichever corner was placed first.
#[test]
fn a_bar_s_error_delta_is_the_same_dragged_up_or_down() {
    let deltas = |from: f32, to: f32| {
        let mut a = App::web("Bar");
        a.calibrate_bars(4);
        a.pull((300.0, from), (300.0, to));
        a.press("Error bars (add to a traced series)");
        let name = a.0.get_by_role_and_label(Role::TextInput, "Name").rect().center();
        a.press_at(name, 1);
        a.enter("SD");
        a.pull((300.0, 250.0), (300.0, 230.0));
        let rows = a.w().session.get_error_delta_rows_by_tuple(0, plottracer_core::model::export_precision::PrecisionMode::Full);
        rows[0].clone().expect("an error").into_iter().flatten().collect::<Vec<f64>>()
    };
    let (down, up) = (deltas(250.0, 400.0), deltas(400.0, 250.0));
    assert_eq!(down.len(), 2, "{down:?}");
    for (d, u) in down.iter().zip(&up) {
        assert!((d - u).abs() < 0.02 && d.abs() < 1.0, "{down:?} dragged down, {up:?} dragged up");
    }
}

#[test]
fn a_moved_bar_handle_loses_the_calibration_and_calibrate_reads_again() {
    let mut a = App::web("Bar");
    a.calibrate_bars(4);
    a.pull((300.0, 400.0), (300.0, 250.0));
    a.press("Calibrate");
    a.pull((300.0, 100.0), (300.0, 0.0));
    a.assert_says("Not calibrated");
    a.calibrate();
    a.assert_number_in(2, 2, 3.75);
}

#[test]
fn a_bar_short_of_the_baseline_keeps_its_value_and_says_so() {
    let mut a = App::web("Bar");
    a.calibrate_bars(4);
    a.pull((350.0, 350.0), (350.0, 250.0));
    a.assert_number_in(2, 2, 5.0);
    for words in ["does not reach the baseline", "value is still measured from it", "clicked short of the baseline", "Span chart"] {
        a.assert_says(words);
    }
    assert!(a.sheet().cell(2, 2).tip.as_ref().is_some_and(|t| t.contains("Double-click to edit") || t.contains("does not reach the baseline")));
    a.pull((150.0, 400.0), (150.0, 250.0));
    a.assert_number_in(0, 2, 5.0);
    a.assert_says("1 bar");
}

#[test]
fn a_typed_bar_value_is_marked_as_the_user_s() {
    let mut a = App::web("Bar");
    a.calibrate_bars(4);
    a.pull((150.0, 400.0), (190.0, 250.0));
    let col = a.sheet().columns[2].title.clone();
    a.type_cell(&col, 0, "7");
    assert_eq!(a.sheet().cell(0, 2).text, "[7]");
}

#[test]
fn an_empty_table_sends_to_data_extraction_and_names_no_tool() {
    for kind in ["Bar", "Box Plot"] {
        let mut a = App::web(kind);
        a.calibrate_bars(4);
        a.key(Key::Num5);
        a.assert_says("Data extraction (4)");
        a.assert_silent("Add points");
        a.assert_silent("Auto-extract");
    }
}

#[test]
fn a_box_plot_offers_color_trace_and_place_points() {
    let mut a = App::web("Box Plot");
    a.calibrate_bars(4);
    assert!(!a.greyed("Color trace"));
    for t in ["Find lines", "Fill a region", "Follow guide points", "Split a line"] {
        assert!(a.greyed(t), "{t}");
    }
    assert!(!a.greyed("Place points"));
}

#[test]
fn stacking_is_a_type_and_reads_each_segment_s_height() {
    let a = App::web("Bar");
    a.assert_says("Horizontal bars");
    for gone in ["Stacked bars", "Bars share a baseline", "Baseline value", "Stack group"] {
        a.assert_silent(gone);
    }
    drop(a);
    let mut a = App::web("Stacked bar");
    a.calibrate_bars(4);
    a.pull((300.0, 400.0), (300.0, 250.0));
    assert!(a.cells(2).iter().any(|c| c.parse() == Ok(5.0)), "{:?}", a.cells(2));
}

#[test]
fn the_tick_convention_moves_the_marks() {
    let mut a = App::web("Bar");
    a.calibrate_bars(4);
    a.press("Unfold calibration");
    assert_eq!(a.count(Role::RadioButton, "Boundaries"), 1);
    let ticks = |a: &App| a.w().session.category_tick_markers(None).iter().map(|m| m.x).collect::<Vec<_>>();
    let was = ticks(&a);
    // clicked as centers, so centers is what is picked
    a.tick(Role::RadioButton, "Boundaries");
    assert_ne!(ticks(&a), was);
    a.tick(Role::RadioButton, "Centers");
    assert_eq!(ticks(&a), was);
}

#[test]
fn the_shared_corner_is_offered_anew_with_each_graph_type() {
    let mut a = App::web("XY");
    a.tick(Role::CheckBox, SHARED);
    assert!(!a.w().common_origin);
    a.pick_type("XY", "Histogram");
    assert!(a.w().common_origin, "the new type offers its own default, not the last one declined");
}

#[test]
fn the_shared_corner_ticked_and_unticked_on_its_own_step() {
    let mut a = App::web("XY");
    a.tick(Role::CheckBox, SHARED);
    a.mark_area((100.0, 100.0), (500.0, 400.0));
    a.tap(200.0, 400.0);
    a.say("0");
    a.tap(400.0, 400.0);
    a.say("10");
    a.assert_says("3/4 - Y1");
    assert_eq!(a.w().session.get_pending_pixel(), None);
    a.tick(Role::CheckBox, SHARED);
    assert!(a.w().session.get_pending_pixel().is_some());
    a.tick(Role::CheckBox, SHARED);
    a.assert_says("3/4 - Y1");
    assert_eq!(a.w().session.get_pending_pixel(), None);
}

#[test]
fn ticking_the_shared_corner_keeps_a_pixel_placed_by_hand_and_a_typed_value() {
    let mut a = App::web("XY");
    a.tick(Role::CheckBox, SHARED);
    a.mark_area((200.0, 200.0), (400.0, 400.0));
    a.tap(200.0, 400.0);
    a.0.event(egui::Event::Text("7".into()));
    a.0.run_steps(2);
    a.tick(Role::CheckBox, SHARED);
    assert_eq!(a.w().value_inputs, ["7"], "nothing is shared by X1");
    a.press("Confirm value");
    a.assert_says("2/4 - X2");
    a.tick(Role::CheckBox, SHARED);
    a.tap(400.0, 400.0);
    a.say("10");
    let mine = a.w().session.get_pending_pixel();
    assert_eq!(mine, None);
    a.tap(200.0, 200.0);
    a.0.event(egui::Event::Text("5".into()));
    a.0.run_steps(2);
    let mine = a.w().session.get_pending_pixel();
    a.tick(Role::CheckBox, SHARED);
    assert_eq!((a.w().value_inputs.clone(), a.w().session.get_pending_pixel()), (vec!["5".to_string()], mine));
    a.assert_says("3/4 - Y1");
}

#[test]
fn del_in_another_series_column_deletes_that_series_point() {
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.tap(150.0, 150.0);
    a.tap(180.0, 180.0);
    a.press("+ Add");
    a.tap(220.0, 220.0);
    a.tap(250.0, 250.0);
    a.pick_series(0);
    a.key(Key::Num5);
    a.press_at(a.cell_at("Series 2 X", 0), 1);
    a.key(Key::Delete);
    let counts: Vec<usize> = a.w().session.get_dataset_infos().iter().map(|i| i.point_count).collect();
    assert_eq!(counts, [2, 1]);
}

#[test]
fn a_candle_takes_four_marks_by_name_and_its_direction_from_the_figure() {
    let mut a = App::web("Candlestick");
    a.calibrate_bars(4);
    a.assert_says("new candle");
    for (i, (y, says)) in [(370.0, "the low"), (340.0, "the lower body edge"), (310.0, "the upper body edge"), (280.0, "the high")].into_iter().enumerate() {
        a.assert_says(says);
        assert_eq!(a.w().session.get_candlestick_glyphs().len(), 0, "{i}");
        a.tap(300.0, y);
    }
    let g = a.w().session.get_candlestick_glyphs();
    assert!(g.len() == 1 && g[0].rising, "nothing told it otherwise");
    let heads = a.heads();
    assert_eq!(heads[heads.len() - 4..], ["Low", "Open", "Close", "High"]);
    assert_eq!(a.cells(2)[1..], ["1", "2", "3", "4"]);
    assert!(a.greyed("Error bars (add to a traced series)"));
    let why = a.0.state().rail_refusal(plottracer_app::rail::RailTool::ErrorBars).unwrap();
    assert!(why.contains("four measured values"), "{why}");
}

/// Its Open and Close were exchanged at every look, so a figure saved and opened again was another one.
#[test]
fn a_candle_that_closed_where_it_opened_is_never_turned() {
    let mut a = App::web("Candlestick");
    a.calibrate_bars(4);
    for (x, y) in [(300.0, 370.0), (300.0, 320.0), (340.0, 320.0), (300.0, 280.0)] {
        a.tap(x, y);
    }
    let tuple = |a: &App| a.w().session.get_dataset().tuples_snapshot()[0].clone();
    let was = tuple(&a);
    let img = a.w().image.clone().unwrap();
    let s = &mut a.0.state_mut().w.session;
    // whichever way the figure's color says it went
    let turned = [false, true].map(|flipped| s.read_candle_directions(&img.rgba, img.width, img.height, Some(flipped)));
    assert_eq!(turned, [0, 0]);
    assert_eq!(tuple(&a), was);
}
