//! The Mosaic type, driven as a user drives it: each test is a case of docs/v3.3-mosaic-cases.md.

mod driver;

use driver::{close, truth, App};
use egui_kittest::kittest::Queryable;
use egui::Key;
use plottracer_app::export_menu::Rendered;
use plottracer_engine::export_capability::ExportTarget;
use plottracer_engine::table_formats::TableFormat;

const NAME: &str = "mosaic-packaging-market";

fn figure() -> App {
    let mut a = App::over("Mosaic", NAME);
    a.mark((74.0, 74.0), (772.0, 640.0));
    a.walk_anchors(&truth(NAME));
    if !a.w().session.is_calibrated() {
        a.calibrate();
    }
    a.0.key_press(Key::Num4);
    a.0.run_steps(3);
    a
}

fn exported(a: &mut App, t: ExportTarget) -> String {
    let w = &mut a.0.state_mut().w;
    w.export_all = true;
    match w.render_export(t, true, false) {
        Ok(Rendered::Text(t)) => t,
        _ => panic!("no text"),
    }
}

/// Every tile of the truth, against the session's.
fn agrees(a: &App) {
    let m = a.w().session.get_mosaic();
    assert_eq!((m.lying, m.strips.len()), (false, 4), "{:?}", m.strips.iter().map(|s| (s.px, s.tiles.len())).collect::<Vec<_>>());
    let t = truth(NAME);
    let mut n = 0;
    for s in t["series"].as_array().unwrap() {
        for (i, want) in s["tiles"].as_array().unwrap().iter().enumerate() {
            let v = |k: &str| want[k].as_f64().unwrap();
            let is = |g: &&plottracer_engine::mosaic::Tile| (g.y.0 - v("yStart")).abs() < 0.6 && (g.y.1 - v("yEnd")).abs() < 0.6;
            let got = m.strips[i].tiles.iter().find(is).unwrap_or_else(|| panic!("no {want} in {:?}", m.strips[i]));
            close(got.x.0, v("xStart"), 0.6);
            close(got.x.1, v("xEnd"), 0.6);
            n += 1;
        }
    }
    assert_eq!((n, m.strips.iter().map(|s| s.tiles.len()).sum::<usize>()), (16, 16));
}

#[test]
fn auto_extract_reads_every_tile_into_a_series_for_each_color() {
    let mut a = figure();
    a.press("Auto-extract all series");
    for _ in 0..3000 {
        if !a.w().extraction.busy() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        a.0.step();
    }
    a.0.run_steps(3);
    a.shot("mosaic-auto");
    assert_eq!(a.w().session.get_dataset_infos().iter().filter(|d| d.point_count == 8).count(), 4, "{:?}", a.w().extraction.said.auto);
    agrees(&a);
    let csv = exported(&mut a, ExportTarget::Table(TableFormat::Csv));
    assert_eq!(csv.lines().next(), Some("Column,Series,X start,X end,Y start,Y end,Width,Height"), "{csv}");
    assert_eq!(csv.lines().count(), 17, "{csv}");
}

#[test]
fn a_tile_is_dragged_by_hand_and_its_column_named() {
    let mut a = figure();
    a.press("Place points");
    a.drag((78.0, 637.0), (313.0, 402.0));
    let m = a.w().session.get_mosaic();
    assert_eq!(m.strips.len(), 1);
    close(m.strips[0].tiles[0].x.1, 34.0, 0.5);
    close(m.strips[0].tiles[0].y.1, 42.0, 0.5);
    a.0.state_mut().w.session.name_mosaic_strip(0, "Europe");
    a.0.state_mut().w.commit();
    a.0.run_steps(3);
    a.shot("mosaic-by-hand");
    a.drag((78.0, 402.0), (313.0, 251.0));
    let m = a.w().session.get_mosaic();
    assert_eq!((m.strips.len(), m.strips[0].tiles.len(), m.strips[0].name.as_deref()), (1, 2, Some("Europe")));
    let csv = exported(&mut a, ExportTarget::Table(TableFormat::Csv));
    assert!(csv.lines().filter(|l| l.starts_with("Europe,Series 1,")).count() == 2, "{csv}");
}
