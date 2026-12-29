//! `docs/v3.4-bands-cases.md` on the screen: a line with a band around it, read from the Error bars card.
mod driver;
use driver::{repo, App};
use plottracer_app::export_menu::Rendered;
use plottracer_app::extraction::RunKind;
use plottracer_core::model::export_precision::PrecisionMode;
use plottracer_engine::export_capability::ExportTarget;
use plottracer_engine::table_formats::TableFormat;
use serde_json::Value;

fn exported(a: &mut App) -> String {
    match a.0.state_mut().w.render_export(ExportTarget::Table(TableFormat::Csv), false, false) {
        Ok(Rendered::Text(t)) => t,
        _ => panic!("no text"),
    }
}

const FIND: &str = "Find error bars and bands";

fn truth(name: &str) -> Value {
    let all: Value = serde_json::from_str(&std::fs::read_to_string(repo().join("fixtures/bands/bands.json")).unwrap()).unwrap();
    all[name].clone()
}

fn points(v: &Value) -> Vec<(f64, f64)> {
    v.as_array().unwrap().iter().map(|p| (p[0].as_f64().unwrap(), p[1].as_f64().unwrap())).collect()
}

/// The walk the card asks for: the data area, then the four ticks.
fn calibrate(a: &mut App, t: &Value) {
    let at = |k: &str| driver::px(&t["calibration"]["anchors"][k]);
    let ((x0, y0), (x1, _), (_, y1)) = (at("x1"), at("x2"), at("y2"));
    a.mark((x0, y1), (x1, y0));
    a.walk_anchors(t);
    a.calibrate();
}

/// The figure calibrated, and each of its lines with its own points and color.
fn figure(name: &str) -> (App, Value) {
    let t = truth(name);
    let mut a = App::opened("XY", &repo().join(format!("fixtures/bands/{name}.png")));
    calibrate(&mut a, &t);
    let w = &mut a.0.state_mut().w;
    assert!(w.session.is_calibrated());
    for (i, (n, s)) in t["series"].as_object().unwrap().iter().enumerate() {
        if i > 0 {
            w.session.add_dataset(None);
        }
        w.session.set_active_dataset(i as i64);
        w.session.rename_dataset(i, n);
        let c = [0, 1, 2].map(|k| s["color"][k].as_f64().unwrap());
        w.session.set_dataset_color(i, c);
        for (x, y) in points(&s["line"]) {
            w.session.add_data_point(x, y).unwrap();
        }
    }
    w.commit();
    a.0.run_steps(4);
    (a, t)
}

fn find(a: &mut App) -> Vec<(String, bool)> {
    a.press("Error bars (add to a traced series)");
    a.0.state_mut().w.error_bars.base_name = "95% CI".into();
    a.0.run_steps(3);
    a.press(FIND);
    assert_eq!(a.w().error_bars.notice, None);
    a.w().error_bars.found.clone().unwrap()
}

/// Every recorded value of a series against the band drawn, in the figure's units.
fn assert_values(a: &App, index: i64, truth: &Value, unit: f64, zero: f64, least: usize) {
    let rows = a.w().session.get_error_rows(index, PrecisionMode::Full);
    let (low, high) = (points(&truth[0]), points(&truth[1]));
    let mut seen = 0;
    for (r, (lo, hi)) in rows.iter().zip(low.iter().zip(&high)) {
        for (got, want) in [(r[0], hi.1), (r[1], lo.1)] {
            let Some(got) = got else { continue };
            let want = (zero - want) * unit;
            assert!((got - want).abs() < 4.0 * unit, "{got} for {want}");
            seen += 1;
        }
    }
    assert!(seen >= least, "{seen} values");
}

fn scale(t: &Value) -> (f64, f64) {
    let a = &t["calibration"]["anchors"];
    let n = |k: &str, f: &str| a[k][f].as_f64().unwrap();
    let unit = (n("y2", "value") - n("y1", "value")) / (n("y1", "py") - n("y2", "py"));
    (unit, n("y1", "py") + n("y1", "value") / unit)
}

#[test]
fn one_press_records_both_edges_at_every_point_of_the_line() {
    let (mut a, t) = figure("one");
    let said = find(&mut a);
    a.shot("band-one");
    assert_eq!(said, vec![("A: both edges of its band at 41 of 41 points.".to_string(), false)]);
    let (unit, zero) = scale(&t);
    assert_values(&a, 0, &t["series"]["A"]["bands"][0], unit, zero, 82);
    let names: Vec<String> = a.w().session.get_error_columns(0).iter().map(|c| c.label.clone()).collect();
    assert_eq!(names, ["95% CI upper", "95% CI lower"]);
    assert_eq!(a.w().session.get_band_edges().iter().map(|e| e.through.len()).collect::<Vec<_>>(), [41, 41], "drawn as two lines");
}

#[test]
fn each_of_two_lines_gets_its_own_band() {
    let (mut a, t) = figure("two");
    let said = find(&mut a);
    a.shot("band-two");
    assert_eq!(said.len(), 2, "{said:?}");
    let (unit, zero) = scale(&t);
    assert_values(&a, 0, &t["series"]["A"]["bands"][0], unit, zero, 78);
    assert_values(&a, 1, &t["series"]["B"]["bands"][0], unit, zero, 78);
}

#[test]
fn each_of_three_lines_whose_bands_lie_over_each_other_gets_its_own() {
    let (mut a, t) = figure("three");
    let said = find(&mut a);
    a.shot("band-three");
    assert_eq!(said.len(), 3, "{said:?}");
    let (unit, zero) = scale(&t);
    for (i, name) in ["A", "B", "C"].into_iter().enumerate() {
        assert_values(&a, i as i64, &t["series"][name]["bands"][0], unit, zero, 74);
    }
}

#[test]
fn a_wider_band_is_recorded_beside_the_inner_one_and_said() {
    let (mut a, t) = figure("nested");
    let said = find(&mut a);
    a.shot("band-nested");
    assert_eq!(said, vec![("A: both edges of its band at 41 of 41 points; the wider band around it is recorded as 95% CI outer.".to_string(), false)]);
    let (unit, zero) = scale(&t);
    assert_values(&a, 0, &t["series"]["A"]["bands"][0], unit, zero, 78);
    let names: Vec<String> = a.w().session.get_dataset_infos().iter().map(|d| d.name.clone()).collect();
    assert_eq!(names, ["A", "95% CI outer upper", "95% CI outer lower"]);
    let colors: Vec<_> = a.w().session.get_dataset_infos().iter().map(|d| format!("{:?}", d.color)).collect();
    assert!(colors.iter().all(|c| *c == colors[0]), "the edges have their line's color: {colors:?}");
    // pressed again, nothing is doubled
    let n: Vec<usize> = a.w().session.get_dataset_infos().iter().map(|d| d.point_count).collect();
    a.press(FIND);
    assert_eq!(a.w().session.get_dataset_infos().iter().map(|d| d.point_count).collect::<Vec<_>>(), n);
}

#[test]
fn an_edge_the_frame_cuts_off_is_listed_and_not_recorded() {
    let (mut a, _) = figure("cut");
    let said = find(&mut a);
    a.shot("band-cut");
    assert!(said[0].1 && said[0].0.contains("stretches without an edge, listed in Places to check"), "{said:?}");
    let places: Vec<String> = a.w().extraction.places.iter().map(|p| a.w().place_text(p)).collect();
    assert!(places.iter().any(|p| p.contains("A: the upper edge of the band could not be told here.")), "{places:?}");
}

#[test]
fn a_filled_area_bars_and_another_lines_band_are_not_recorded() {
    for name in ["area", "bars", "part"] {
        let (mut a, _) = figure(name);
        let said = find(&mut a);
        assert!(a.w().session.get_error_columns(0).is_empty(), "{name}: {said:?}");
    }
    let (mut a, _) = figure("crossing");
    find(&mut a);
    assert!(a.w().session.get_error_columns(0).is_empty());
    assert_eq!(a.w().session.get_error_columns(1).len(), 2);
}

/// The figure read by Auto-extract, then the card's one press: what is said of each series.
fn read_and_find(name: &str) -> (App, Vec<(String, bool)>) {
    let mut a = App::opened("XY", &repo().join(format!("fixtures/bands/{name}.png")));
    calibrate(&mut a, &truth(name));
    a.0.state_mut().w.run_now(RunKind::AutoExtract);
    a.0.run_steps(3);
    let said = find(&mut a);
    a.shot(&format!("band-traced-{name}"));
    (a, said)
}

#[test]
fn a_line_traced_by_the_program_itself_gets_its_band_too() {
    for (name, least) in [("one", 200), ("gray", 176), ("outlined", 200), ("nested", 200), ("two", 190)] {
        let (a, said) = read_and_find(name);
        let whole: usize = said[0].0.split("band at ").nth(1).and_then(|t| t.split(' ').next()).and_then(|n| n.parse().ok()).unwrap_or(0);
        assert!(whole >= least, "{name}: {said:?}");
        // the curve is still drawn as one, with its edges
        assert!(!a.w().session.series_lines("#000000").is_empty(), "{name}");
        assert!(a.w().extraction.places.len() < 12, "{name}: {}", a.w().extraction.places.len());
    }
}

#[test]
fn edges_drawn_as_lines_are_no_series_of_their_own_and_that_is_said() {
    let mut a = App::opened("XY", &repo().join("fixtures/bands/outlined.png"));
    calibrate(&mut a, &truth("outlined"));
    a.0.state_mut().w.run_now(RunKind::AutoExtract);
    a.0.run_steps(3);
    let names = |a: &App| a.w().session.get_dataset_infos().iter().map(|d| d.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&a), ["Series 1"]);
    let w = a.w();
    let texts: Vec<String> = w.extraction.places.iter().map(|p| w.place_text(p)).collect();
    assert!(texts.iter().any(|t| t.contains("a shaded band lies around it") && t.contains("not kept as series")), "{texts:?}");
    assert!(texts.iter().all(|t| !t.contains("Series 1 2") && !t.contains("Series 1 3") && !t.starts_with(':')), "{texts:?}");
    // lines whose bands lie over each other are all kept
    let mut a = App::opened("XY", &repo().join("fixtures/bands/two.png"));
    calibrate(&mut a, &truth("two"));
    a.0.state_mut().w.run_now(RunKind::AutoExtract);
    assert!(names(&a).starts_with(&["Series 1".into(), "Series 2".into()]), "{:?}", names(&a));
    assert!(a.w().session.get_dataset_infos()[..2].iter().all(|d| d.point_count > 190));
}

#[test]
fn auto_extract_says_where_a_band_lies_and_the_note_goes_once_it_is_recorded() {
    let mut a = App::opened("XY", &repo().join("fixtures/bands/one.png"));
    calibrate(&mut a, &truth("one"));
    a.0.state_mut().w.run_now(RunKind::AutoExtract);
    let notes = |a: &App| a.w().extraction.places.iter().map(|p| a.w().place_text(p)).filter(|t| t.contains("a shaded band lies around it")).count();
    assert_eq!(notes(&a), 1);
    find(&mut a);
    assert_eq!(notes(&a), 0);
}

#[test]
fn the_edges_go_out_with_the_data() {
    let (mut a, t) = figure("nested");
    find(&mut a);
    let text = exported(&mut a);
    a.0.state_mut().w.export_all = true;
    let all = exported(&mut a);
    let rows: Vec<Vec<&str>> = text.lines().map(|l| l.split(',').collect()).collect();
    assert!(text.contains("95% CI upper") && all.contains("95% CI outer upper") && all.contains("95% CI outer lower"), "{all}");
    let count = points(&t["series"].as_object().unwrap().values().next().unwrap()["line"]).len();
    let head = rows.iter().position(|r| r.iter().any(|c| c.contains("95% CI upper"))).unwrap();
    let (y, upper) = (rows[head].iter().position(|c| *c == "Y").unwrap(), rows[head].iter().position(|c| c.contains("95% CI upper")).unwrap());
    let above = rows[head + 1..].iter().filter(|r| r.len() > upper).filter(|r| matches!((r[y].parse::<f64>(), r[upper].parse::<f64>()), (Ok(a), Ok(b)) if b > a)).count();
    assert_eq!(above, count, "{text}");
}

#[test]
fn a_curve_without_error_bars_is_not_taken_for_one() {
    let (a, said) = read_and_find("part");
    assert_eq!(a.w().session.get_error_columns(0).len(), 0, "{said:?}");
    let (a, said) = read_and_find("crossing");
    let i = a.w().session.get_dataset_infos().iter().find(|d| d.color[1] < 60.0).unwrap().index as i64;
    let ends = a.w().session.get_error_rows(i, PrecisionMode::Full).iter().flatten().flatten().count();
    // where it runs along the other line's ink
    let at: Vec<_> = a.w().session.get_error_whiskers().iter().filter(|g| !g.on_band).map(|g| (g.shape.bar.from, g.shape.bar.to)).collect();
    assert!(ends <= 1, "{ends}: {said:?} {at:?}");
}

#[test]
fn a_band_is_still_one_when_the_project_is_opened_again() {
    let (mut a, _) = figure("one");
    find(&mut a);
    let before = a.w().session.get_band_edges();
    let w = &mut a.0.state_mut().w;
    w.undo();
    assert!(w.session.get_band_edges().is_empty(), "one step back");
    w.redo();
    assert_eq!(w.session.get_band_edges(), before);
}
