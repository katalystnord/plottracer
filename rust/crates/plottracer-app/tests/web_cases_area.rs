//! Today's cases for the data area and for what automatic axis detection leaves behind.
mod driver;
mod web;
use driver::*;
use egui::Key;
use plottracer_engine::data_area::DataArea;

fn corners(a: &App) -> [i32; 4] {
    let r = a.area().unwrap();
    let (tl, br) = (a.of(r.x, r.y), a.of(r.x + r.width, r.y + r.height));
    [tl.0, tl.1, br.0, br.1].map(|v| v.round() as i32)
}

fn same(a: Option<DataArea>, b: Option<DataArea>) -> bool {
    let k = |r: DataArea| (r.x, r.y, r.width, r.height);
    a.map(k) == b.map(k)
}

#[test]
fn the_card_asks_for_the_data_area_first_and_a_mere_click_marks_none() {
    let mut a = App::web("XY");
    a.assert_says("drag on image");
    a.tap(150.0, 150.0);
    assert!(a.area().is_none() && a.w().session.get_pending_pixel().is_none());
    a.mark_area((90.0, 90.0), (410.0, 260.0));
    assert_eq!(corners(&a), [90, 90, 410, 260]);
    a.assert_says("marked");
    a.assert_says("Calibration step 1/4 - X1");
    a.tap(100.0, 250.0);
    assert!(a.w().session.get_pending_pixel().is_some());
}

#[test]
fn its_corners_move_only_while_the_card_is_open() {
    let mut a = App::web("XY");
    a.mark_area((90.0, 90.0), (410.0, 260.0));
    a.pull((410.0, 260.0), (430.0, 270.0));
    assert_eq!(corners(&a), [90, 90, 430, 270]);
    a.press("Fold calibration");
    let was = a.area();
    a.pull((430.0, 270.0), (460.0, 290.0));
    assert!(same(a.area(), was));
}

#[test]
fn its_chip_asks_for_it_again_and_is_put_down_with_the_card() {
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.press("Calibrate");
    a.press("Data area");
    a.assert_says("Mark the data area: drag a box");
    a.pull((80.0, 80.0), (420.0, 270.0));
    assert_eq!(corners(&a), [80, 80, 420, 270]);
    assert!(a.calibrated());
    a.press("Data area");
    a.assert_says("Mark the data area: drag a box");
    a.press("Pan");
    a.press("Calibrate");
    a.assert_silent("Mark the data area: drag a box");
}

#[test]
fn every_type_asks_for_it_first_and_a_change_of_type_keeps_it() {
    for kind in ["Polar", "Ternary", "Map", "Circular Chart Recorder", "Spider / Radar", "Pie / Donut"] {
        let a = App::web(kind);
        a.assert_says("drag on image");
        a.assert_says("Mark the data area: drag a box from one corner of the plot to the opposite corner");
    }
    for (kind, id) in [("Polar", "polar"), ("Contour", "contour")] {
        let mut a = App::web("XY");
        a.calibrate_standard();
        let was = a.area();
        a.pick_type("XY", kind);
        if a.has("Continue and discard it?") {
            a.press("OK");
        }
        assert_eq!(a.w().config_id, id);
        assert!(same(a.area(), was));
    }
}

#[test]
fn categories_clicked_by_hand_bring_no_offer_of_names() {
    let mut a = App::web("Bar");
    a.calibrate_bars(4);
    a.press("Unfold calibration");
    a.assert_silent("read from the labels");
    a.assert_silent("Use them");
    assert!(a.shows("Read labels from the figure") && a.shows("Find the figure's own ticks"));
    let (ticks, names) = (a.label_at("Ticks at"), a.label_at("Names"));
    assert!(ticks.y < names.y);
    a.assert_silent("# Series");
}

#[test]
fn a_drawn_figure_is_detected_with_its_scales_its_frame_and_the_shared_corner() {
    let read = |file: &str| {
        let mut a = App::web_over("XY", &repo().join(format!("engine/__tests__/fixtures/vector/{file}.pdf")));
        a.until("the page's drawing", |a| a.w().extraction.inputs.drawing.is_some());
        a.press("Automatic axis detection");
        a
    };
    let value = |a: &App, k: &str| a.w().session.get_placed_points().get(k).map(|p| p.values.join(","));
    let mut a = read("labels-linear");
    let got: Vec<_> = ["x1", "x2", "y1", "y2"].iter().map(|k| value(&a, k)).collect();
    assert_eq!(got, ["0", "100", "0", "3500"].map(|v| Some(v.to_string())));
    assert!(!a.calibrated() && a.w().common_origin);
    a.calibrate();
    let mut a = read("labels-log");
    let o = a.w().session.get_options().clone();
    assert_eq!((o.get("isLogX").map(String::as_str), o.get("isLogY").map(String::as_str)), (Some("false"), Some("true")));
    assert_eq!(value(&a, "x2").as_deref(), Some("10"));
    let r = a.area().unwrap();
    close(r.height / r.width, 166.32 / 223.2, 0.005);
    a.ctrl(Key::Z);
    assert!(a.area().is_none());
    assert_ne!(value(&a, "x2").as_deref(), Some("10"));
    let a = read("labels-twin");
    assert_eq!(value(&a, "y2").as_deref(), Some("30"));
    let a = read("labels-refused");
    assert_eq!((value(&a, "x1").as_deref(), value(&a, "x2").as_deref(), value(&a, "y2")), (Some("0"), Some("10"), None));
}
