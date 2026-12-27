//! The Mosaic type, driven as a user drives it: each test is a case of docs/v3.3-mosaic-cases.md.

mod driver;

use driver::{close, truth, App};
use egui::Key;
use plottracer_app::export_menu::Rendered;
use plottracer_app::raster::Raster;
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

fn read_all(a: &mut App) {
    a.press("Auto-extract all series");
    for _ in 0..3000 {
        if !a.w().extraction.busy() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        a.0.step();
    }
    a.0.run_steps(3);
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
    read_all(&mut a);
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

/// A figure cut close has more of its commonest tile than of its paper, which is what a figure's paper is told by.
#[test]
fn a_figure_cut_close_keeps_the_tiles_of_its_commonest_color() {
    let (w, h) = (440usize, 340usize);
    let mut r = Raster { rgba: vec![255; w * h * 4], width: w, height: h };
    for y in 20..320 {
        for x in 20..420 {
            let red = if x < 260 { y < 80 } else { y < 140 };
            r.rgba[(y * w + x) * 4..][..3].copy_from_slice(if red { &[214, 39, 40] } else { &[31, 119, 180] });
        }
    }
    let dir = std::env::temp_dir().join(format!("plottracer-mosaic-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("cut-close.png");
    std::fs::write(&file, r.to_png().unwrap()).unwrap();
    let mut a = App::opened("Mosaic", &file);
    a.mark((20.0, 20.0), (420.0, 320.0));
let at = |px: u32, py: u32, value: u32| serde_json::json!({ "px": px, "py": py, "value": value });
    a.walk_anchors(&serde_json::json!({ "calibration": { "anchors": { "x1": at(20, 320, 0), "x2": at(420, 320, 100), "y1": at(20, 320, 0), "y2": at(20, 20, 100) } } }));
    a.calibrate();
    a.0.key_press(Key::Num4);
    a.0.run_steps(3);
    read_all(&mut a);
    let m = a.w().session.get_mosaic();
    assert_eq!(m.strips.iter().map(|s| s.tiles.len()).collect::<Vec<_>>(), [2, 2], "{:?}", a.w().extraction.said.auto);
}

#[test]
fn a_project_keeps_the_tiles_and_their_names() {
    let mut a = figure();
    read_all(&mut a);
    let before = exported(&mut a, ExportTarget::Json);
    let path = std::env::temp_dir().join(format!("plottracer-mosaic-{}.zip", std::process::id()));
    std::fs::write(&path, a.w().project_to_save().unwrap().bytes().unwrap()).unwrap();
    let mut again = figure();
    // nothing to lose: it opens without a question
    again.0.state_mut().w.mark_clean();
    again.0.state_mut().open_path(&path);
    again.0.run_steps(3);
    std::fs::remove_file(&path).unwrap();
    assert_eq!(again.w().config_id, "mosaic");
    assert_eq!(exported(&mut again, ExportTarget::Json), before);
}

/// Four tiles to a column in neighboring steps of one blue, no legend: a series for each.
#[test]
fn a_mosaic_in_shades_of_one_blue_gives_every_series() {
    let blues = [[222u8, 235, 247], [198, 219, 239], [158, 202, 225], [107, 174, 214]];
    let (w, h) = (600usize, 480usize);
    let mut rgba = vec![255u8; w * h * 4];
    for y in 40..440 {
        for x in 100..500 {
            let c = (x - 100) / 100;
            let tile = [90 + 20 * c, 190 + 25 * c, 300 + 15 * c].iter().filter(|&&q| y - 40 >= q).count();
            rgba[(y * w + x) * 4..][..3].copy_from_slice(&blues[tile]);
        }
    }
    let mut a = figure();
    a.0.state_mut().w.image = Some(std::sync::Arc::new(plottracer_app::raster::Raster { rgba, width: w, height: h }));
    a.0.state_mut().w.session.set_data_area(plottracer_engine::data_area::DataArea { x: 100.0, y: 40.0, width: 400.0, height: 400.0 });
    read_all(&mut a);
    let counts: Vec<usize> = (0..a.w().session.series_count()).map(|i| a.w().session.get_tuple_rows(Some(i)).len()).filter(|n| *n > 0).collect();
    assert_eq!(counts, [4, 4, 4, 4], "{:?}", a.w().extraction.said.auto);
}
