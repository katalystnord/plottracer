//! Export at common X values: each case by its name.

use plottracer_core::model::date_conversion::Clock;
use plottracer_core::model::export_precision::PrecisionMode;
use plottracer_core::model::export_values::ExportValue;
use plottracer_core::model::plot_data_axes::{axes_from_entry, AnyAxes};
use plottracer_core::model::axes::xy::XYAxes;
use plottracer_engine::common_x::{apart_note, at_common_x, common_x_section, same_x_axis, usual_step, CommonX, OnAxes, XValues};
use plottracer_engine::csv_export::{ExportRow, PointRole, SeriesForCsv};
use plottracer_engine::table_formats::{render_table, RenderOptions, TableFormat};
use serde_json::json;

/// 0 to 10 over 400 pixels, 0 to 100 over 300 pixels; or X from 1 to 10000 on a log axis; or days.
fn axes(x: (&str, &str), log: bool) -> XYAxes {
    let e = json!({ "name": "XY", "type": "XYAxes", "isLogX": log, "isLogY": false, "calibrationPoints": [
        { "px": 100, "py": 400, "dx": x.0, "dy": "0", "dz": null }, { "px": 500, "py": 400, "dx": x.1, "dy": "0", "dz": null },
        { "px": 100, "py": 400, "dx": x.0, "dy": "0", "dz": null }, { "px": 100, "py": 100, "dx": x.0, "dy": "100", "dz": null }] });
    let clock = Clock::new(0.0, &plottracer_core::model::date_conversion::Utc);
    let AnyAxes::XY(a) = axes_from_entry(&e, &clock).unwrap().unwrap().axes else { panic!() };
    a
}

fn series(name: &str, at: &[(f64, f64)]) -> SeriesForCsv {
    SeriesForCsv { name: name.into(), rows: at.iter().map(|&(px, py)| ExportRow { px, py, values: vec![], role: None, supplied: None }).collect(), ..Default::default() }
}

fn one(axes: &XYAxes, rows: &[SeriesForCsv], x: XValues, p: PrecisionMode) -> Result<CommonX, String> {
    at_common_x(&[OnAxes { axes, rows: rows.to_vec() }], x, p)
}

fn csv(c: &CommonX) -> String {
    render_table(&[common_x_section(c, &["X".into(), "Y".into()])], TableFormat::Csv, RenderOptions { decimal_comma: false }).replace('\r', "").trim_end().into()
}

fn table(a: &XYAxes, s: &[SeriesForCsv], x: XValues) -> String {
    csv(&one(a, s, x, PrecisionMode::Auto).unwrap())
}

#[test]
fn every_series_has_a_row_at_the_x_values_of_all_and_a_blank_past_its_ends() {
    let s = [series("A", &[(100.0, 400.0), (300.0, 200.0)]), series("B", &[(200.0, 400.0), (400.0, 250.0)])];
    assert_eq!(table(&axes(("0", "10"), false), &s, XValues::EverySeries), "X,A Y,B Y\n0,0,\n2.5,33.3,0\n5,66.7,25\n7.5,,50");
}

#[test]
fn every_series_is_read_at_the_x_values_of_one() {
    let s = [series("A", &[(100.0, 400.0), (300.0, 200.0)]), series("B", &[(200.0, 400.0), (400.0, 250.0)])];
    assert_eq!(table(&axes(("0", "10"), false), &s, XValues::Series(1)), "X,A Y,B Y\n2.5,33.3,0\n7.5,,50");
}

#[test]
fn even_steps_are_the_multiples_of_the_step_and_exact_numbers() {
    let s = [series("A", &[(105.0, 400.0), (141.0, 400.0)])];
    assert_eq!(table(&axes(("0", "10"), false), &s, XValues::Step(0.1)), "X,A Y\n0.2,0\n0.3,0\n0.4,0\n0.5,0\n0.6,0\n0.7,0\n0.8,0\n0.9,0\n1,0");
}

#[test]
fn a_log_axis_has_so_many_rows_a_decade_and_is_read_along_its_own_scale() {
    let s = [series("A", &[(100.0, 400.0), (500.0, 100.0)])];
    assert_eq!(table(&axes(("1", "10000"), true), &s, XValues::Step(1.0)), "X,A Y\n1,0\n10,25\n100,50\n1000,75\n10000,100");
}

#[test]
fn a_date_axis_has_a_row_every_so_many_days_in_the_axis_own_way_of_writing() {
    let s = [series("A", &[(100.0, 400.0), (500.0, 100.0)])];
    let a = axes(("2020/01/01", "2020/01/11"), false);
    assert_eq!(table(&a, &s, XValues::Step(5.0)), "X,A Y\n2020/01/01,0\n2020/01/06,50\n2020/01/11,100");
    let full = csv(&one(&a, &s, XValues::Step(5.0), PrecisionMode::Full).unwrap());
    assert!(full.contains("\n2020/01/06,"), "{full}");
    let t = table(&a, &s, XValues::EverySeries);
    assert_eq!(t, "X,A Y\n2020/01/01,0\n2020/01/11,100");
}

#[test]
fn a_point_of_its_own_stays_as_recorded_and_only_what_lies_between_is_called_interpolated() {
    let s = [series("A", &[(100.0, 400.0), (300.0, 200.0)]), series("B", &[(200.0, 390.0)])];
    let c = one(&axes(("0", "10"), false), &s, XValues::EverySeries, PrecisionMode::Full).unwrap();
    let roles: Vec<_> = c.series[0].rows.iter().map(|r| r.role).collect();
    assert_eq!(roles, [None, Some(PointRole::Interpolated), None]);
    assert_eq!(c.series[1].rows[0].values[1], ExportValue::Null);
}

#[test]
fn points_clicked_in_any_order_are_read_from_left_to_right() {
    let s = [series("A", &[(300.0, 200.0), (100.0, 400.0), (200.0, 300.0)])];
    assert_eq!(table(&axes(("0", "10"), false), &s, XValues::EverySeries), "X,A Y\n0,0\n2.5,33.3\n5,66.7");
}

#[test]
fn a_loop_is_left_out_by_name_and_the_others_stay() {
    let round: Vec<(f64, f64)> = (0..40).map(|k| f64::from(k) * 0.157).map(|t| (300.0 + 80.0 * t.cos(), 250.0 + 80.0 * t.sin())).collect();
    let a = axes(("0", "10"), false);
    let c = one(&a, &[series("A", &[(100.0, 400.0), (300.0, 200.0)]), series("Loop", &round)], XValues::EverySeries, PrecisionMode::Auto).unwrap();
    assert_eq!((c.series.len(), c.left_out.as_slice()), (1, &["Loop".to_string()][..]));
    assert_eq!(csv(&c).lines().count(), 3, "its X values are not used either");
    let alone = one(&a, &[series("Loop", &round)], XValues::EverySeries, PrecisionMode::Auto).err().unwrap();
    assert_eq!(alone, "\u{201c}Loop\u{201d} has several Y at one X: it goes back in X, or points stand above each other. Export the points as recorded.");
}

#[test]
fn a_steep_line_that_wavers_by_less_than_a_pixel_is_still_a_line() {
    let steep: Vec<(f64, f64)> = (0..100).map(|k| (200.0 + if k % 2 == 0 { 0.0 } else { -0.8 } + f64::from(k) * 0.2, 400.0 - 3.0 * f64::from(k))).collect();
    let c = one(&axes(("0", "10"), false), &[series("A", &steep)], XValues::EverySeries, PrecisionMode::Auto).unwrap();
    assert!(c.left_out.is_empty());
}

#[test]
fn a_step_that_cannot_be_is_refused_in_words() {
    let a = axes(("0", "10"), false);
    let s = [series("A", &[(105.0, 400.0), (300.0, 200.0)])];
    let said = |x| one(&a, &s, x, PrecisionMode::Auto).err().unwrap();
    assert_eq!(said(XValues::Step(0.0)), "The step between X values has to be a number above 0.");
    assert_eq!(said(XValues::Step(1e-9)), "That step makes more than 100,000 rows. Choose a wider one.");
    assert_eq!(said(XValues::Step(100.0)), "No multiple of that step lies within the points. Choose a smaller one.");
    assert_eq!(one(&a, &[series("A", &[])], XValues::EverySeries, PrecisionMode::Auto).err().unwrap(), "There are no points to export yet.");
}

#[test]
fn the_step_offered_gives_ten_rows_or_more() {
    assert_eq!(usual_step(&axes(("0", "10"), false), 0.0, 10.0), 1.0);
    assert_eq!(usual_step(&axes(("0", "10"), false), 0.0, 0.7), 0.05);
    assert_eq!(usual_step(&axes(("1", "1000"), true), 1.0, 1000.0), 1.0);
}

/// A second Y axis over the same X: one table, each series on its own Y.
#[test]
fn graphs_with_one_x_axis_share_the_table_and_keep_their_own_y() {
    let left = axes(("0", "10"), false);
    let right = {
        let e = json!({ "name": "XY", "type": "XYAxes", "isLogX": false, "isLogY": false, "calibrationPoints": [
            { "px": 200, "py": 400, "dx": "2.5", "dy": "0", "dz": null }, { "px": 500, "py": 400, "dx": "10", "dy": "0", "dz": null },
            { "px": 500, "py": 400, "dx": "10", "dy": "0", "dz": null }, { "px": 500, "py": 100, "dx": "10", "dy": "3", "dz": null }] });
        let AnyAxes::XY(a) = axes_from_entry(&e, &Clock::new(0.0, &plottracer_core::model::date_conversion::Utc)).unwrap().unwrap().axes else { panic!() };
        a
    };
    let a = OnAxes { axes: &left, rows: vec![series("A", &[(100.0, 400.0), (300.0, 200.0)])] };
    let b = OnAxes { axes: &right, rows: vec![series("B", &[(200.0, 400.0), (400.0, 100.0)])] };
    assert!(same_x_axis(&left, &b));
    assert_eq!(csv(&at_common_x(&[a, b], XValues::EverySeries, PrecisionMode::Auto).unwrap()), "X,A Y,B Y\n0,0,\n2.5,33.3,0\n5,66.7,1.5\n7.5,,3");
    // an axis that says something else at the same places, or runs on another scale, is another axis
    let (other, log) = (axes(("0", "20"), false), axes(("1", "10000"), true));
    for x in [&other, &log] {
        assert!(!same_x_axis(&left, &OnAxes { axes: x, rows: vec![series("B", &[(200.0, 400.0)])] }));
    }
    let apart = |names: &[&str]| apart_note(&names.iter().map(|n| n.to_string()).collect::<Vec<_>>());
    assert_eq!(apart(&[]), None);
    assert_eq!(apart(&["Inset"]).unwrap(), "\u{201c}Inset\u{201d} does not have this X axis, so it is not in this table.");
    assert!(apart(&["Inset", "Bars"]).unwrap().contains("\u{201c}Inset\u{201d} and \u{201c}Bars\u{201d} do not have"));
}

fn left_out(points: &[(f64, f64)]) -> Vec<String> {
    let s = [series("Straight", &[(100.0, 400.0), (500.0, 100.0)]), series("A", points)];
    one(&axes(("0", "10"), false), &s, XValues::EverySeries, PrecisionMode::Auto).unwrap().left_out
}

#[test]
fn a_hysteresis_loop_with_few_points_is_left_out_by_name() {
    let few = [(100.0, 400.0), (200.0, 370.0), (300.0, 310.0), (400.0, 220.0), (500.0, 100.0), (400.0, 160.0), (300.0, 240.0), (200.0, 320.0), (100.0, 400.0)];
    assert_eq!(left_out(&few), ["A"]);
    // read closely, with the way back only ten pixels over the way out and between its points
    let out = (0..21).map(|k| 100.0 + 20.0 * f64::from(k)).map(|x| (x, 450.0 - x * 0.7));
    let back = (0..20).map(|k| 490.0 - 20.0 * f64::from(k)).map(|x| (x, 440.0 - x * 0.7));
    assert_eq!(left_out(&out.chain(back).collect::<Vec<_>>()), ["A"]);
    // and half a pixel at a time
    let fine = (0..1200).map(|k| f64::from(k) * std::f64::consts::TAU / 1200.0).map(|t| (300.0 + 90.0 * t.cos(), 250.0 + 5.0 * t.sin()));
    assert_eq!(left_out(&fine.collect::<Vec<_>>()), ["A"]);
}

#[test]
fn points_added_later_between_the_others_do_not_make_a_loop() {
    assert!(left_out(&[(100.0, 400.0), (200.0, 330.0), (300.0, 260.0), (400.0, 150.0), (500.0, 100.0), (150.0, 360.0), (250.0, 300.0), (450.0, 120.0)]).is_empty());
    assert!(left_out(&[(300.0, 200.0), (500.0, 100.0), (100.0, 400.0), (200.0, 300.0), (400.0, 150.0)]).is_empty());
}

#[test]
fn replicates_at_one_x_are_not_silently_reduced_to_the_first() {
    assert_eq!(left_out(&[(100.0, 300.0), (100.0, 250.0), (100.2, 200.0), (300.0, 150.0), (300.0, 120.0)]), ["A"]);
    // the same point twice is one Y
    assert!(left_out(&[(100.0, 300.0), (100.0, 300.5), (300.0, 150.0)]).is_empty());
}

#[test]
fn stepped_dates_are_written_to_the_day_on_an_axis_typed_in_months() {
    let s = [series("A", &[(100.0, 400.0), (500.0, 100.0)])];
    let xs = |a: &XYAxes, step: f64| table(a, &s, XValues::Step(step)).lines().skip(1).map(|l| l.split(',').next().unwrap().to_string()).collect::<Vec<_>>();
    let months = xs(&axes(("1990/01", "2020/01"), false), 1000.0);
    assert_eq!(months[..3], ["1990/01/01", "1992/09/27", "1995/06/24"]);
    let days = xs(&axes(("2020/01/01", "2020/01/03"), false), 0.5);
    assert_eq!(days[..3], ["2020/01/01 00:00", "2020/01/01 12:00", "2020/01/02 00:00"]);
}

#[test]
fn a_bridged_point_keeps_its_role_at_common_x() {
    let mut s = [series("A", &[(100.0, 400.0), (300.0, 200.0), (500.0, 100.0)])];
    s[0].rows[1].role = Some(PointRole::Bridged);
    let c = one(&axes(("0", "10"), false), &s, XValues::EverySeries, PrecisionMode::Full).unwrap();
    assert_eq!(c.series[0].rows.iter().map(|r| r.role).collect::<Vec<_>>(), [None, Some(PointRole::Bridged), None]);
}
