//! The same presses with the bundled models doing the reading, on the figures `ui/__tests__/workspace.e2e.test.ts`
//! uses, against what that suite expects today's app to say.

use plottracer_app::extraction::RunKind;
use plottracer_app::model_reader::ModelReader;
use plottracer_app::raster::Raster;
use plottracer_app::workspace::Workspace;
use plottracer_engine::data_area::DataArea;
use plottracer_engine::tool_mode::ToolMode;
use plottracer_models::reader::ModelDirs;
use plottracer_models::Models;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn json(path: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(repo().join(path)).unwrap()).unwrap()
}

/// One set of models for every test: loading them is the slow part.
fn models() -> Models {
    static M: OnceLock<Models> = OnceLock::new();
    M.get_or_init(|| Models::new(ModelDirs::find(), None)).clone()
}

fn open(path: &str, config: &str, area: [f64; 4]) -> Workspace {
    let mut w = Workspace::default();
    w.extraction.inputs.readers = Some(Arc::new(ModelReader(models())));
    w.change_type(config);
    w.open_image(Arc::new(Raster::open(&repo().join(path)).unwrap()), "figure.png".into());
    w.canvas_size = (1600.0, 1200.0);
    w.fit();
    w.capture_figure();
    // a spider is searched inside its own web
    if area != [0.0; 4] {
        w.session.set_data_area(DataArea { x: area[0], y: area[1], width: area[2] - area[0], height: area[3] - area[1] });
    }
    w.commit();
    w
}

/// Each click, and the values typed after it.
fn walk(w: &mut Workspace, clicks: &[(f64, f64, &[f64])]) {
    for (x, y, values) in clicks {
        w.canvas_click(*x, *y);
        for v in *values {
            w.value_inputs[0] = v.to_string();
            w.confirm_value();
        }
    }
    w.run_calibration();
    assert!(w.session.is_calibrated(), "{:?}, at {:?}", w.session.get_calibration_error(), w.session.get_current_step().map(|s| s.key));
}

fn xy(path: &str, t: &Value) -> Workspace {
    let a = |k: &str, f: &str| t["calibration"]["anchors"][k][f].as_f64().unwrap();
    let mut w = open(path, "xy", [a("x1", "px"), a("y2", "py"), a("x2", "px"), a("x1", "py")]);
    walk(
        &mut w,
        &[
            (a("x1", "px"), a("x1", "py"), &[a("x1", "value")]),
            (a("x2", "px"), a("x2", "py"), &[a("x2", "value"), a("y1", "value")]),
            (a("y2", "px"), a("y2", "py"), &[a("y2", "value")]),
        ],
    );
    w
}

fn mark(w: &mut Workspace, b: [f64; 4]) {
    w.mark_legend(DataArea { x: b[0], y: b[1], width: b[2] - b[0], height: b[3] - b[1] });
}

fn auto_extract(w: &mut Workspace) -> Vec<String> {
    w.run_now(RunKind::AutoExtract);
    w.extraction.said.auto.clone().unwrap_or_else(|| panic!("{:?}", w.calib.refusal))
}

fn names(w: &Workspace) -> Vec<String> {
    w.session.get_dataset_infos().into_iter().map(|d| d.name).collect()
}

fn four(v: &Value) -> [f64; 4] {
    [0, 1, 2, 3].map(|i| v[i].as_f64().unwrap())
}

/// (values of the series of this name, the truth's points for it)
fn read_and_truth(w: &mut Workspace, s: &Value) -> (Vec<[f64; 2]>, Vec<[f64; 2]>) {
    let at = names(w).iter().position(|n| *n == s["name"]).unwrap_or_else(|| panic!("no {} in {:?}", s["name"], names(w)));
    w.session.set_active_dataset(at as i64);
    let read = w.session.get_data_points().iter().filter_map(|p| p.data.as_ref().map(|d| [d[0], d[1]])).collect();
    let truth = s["points"].as_array().unwrap().iter().map(|p| [p["x"].as_f64().unwrap(), p["y"].as_f64().unwrap()]).collect();
    (read, truth)
}

/// The grouped bar chart picture: two pixels a point, y down.
fn bars_picture() -> (Workspace, [f64; 4]) {
    let t = json("rust/fixtures/engine/vector/bars-grouped.truth.json");
    let px = |x: f64, y: f64| (x * 2.0, 432.0 - y * 2.0);
    let b = four(&t["box"]);
    let (tl, br) = (px(b[0], b[3]), px(b[2], b[1]));
    let mut w = open("rust/fixtures/engine/vector/bars-grouped.png", "bar", [tl.0, tl.1, br.0, br.1]);
    let v = |i: usize, k: usize| t["value"][i][k].as_f64().unwrap();
    let c = &t["category"];
    let n = c["count"].as_f64().unwrap();
    let end = |from: &str, to: &str| {
        let at = |k: usize| c[from][k].as_f64().unwrap() + (c[to][k].as_f64().unwrap() - c[from][k].as_f64().unwrap()) / (2.0 * n);
        px(at(0), at(1))
    };
    let (p1, p2, c1, cn) = (px(b[0], v(0, 1)), px(b[0], v(1, 1)), end("from", "to"), end("to", "from"));
    walk(&mut w, &[(p1.0, p1.1, &[0.0]), (p2.0, p2.1, &[v(1, 0)]), (c1.0, c1.1, &[]), (cn.0, cn.1, &[n])]);
    let l = four(&t["legend"]["box"]);
    let (a, b) = (px(l[0], l[3]), px(l[2], l[1]));
    (w, [a.0, a.1, b.0, b.1])
}

#[test]
fn auto_detect_legend_finds_it_and_auto_extract_reads_each_entrys_bars() {
    let (mut w, l) = bars_picture();
    w.run_now(RunKind::DetectLegend);
    let r = w.session.get_legend_region().unwrap_or_else(|| panic!("{:?}", w.calib.refusal));
    assert!(r.x >= l[0] - 3.0 && r.y >= l[1] - 3.0 && r.x + r.width <= l[2] + 3.0 && r.y + r.height <= l[3] + 3.0, "{r:?} in {l:?}");
    assert!(r.width * r.height > 0.5 * (l[2] - l[0]) * (l[3] - l[1]));
    mark(&mut w, [l[0] - 3.0, l[1] - 3.0, l[2] + 3.0, l[3] + 3.0]);
    assert_eq!(auto_extract(&mut w)[..2], ["A: 5 bars", "B: 5 bars"]);
    assert_eq!(names(&w), ["A", "B"]);
}

#[test]
fn blue_and_sky_blue_bars_in_black_outlines_are_both_read_and_so_are_their_error_bars() {
    let mut w = open("rust/fixtures/engine/errorbars/r-barplot-skyblue.png", "bar", [170.0, 250.0, 1240.0, 1148.0]);
    walk(&mut w, &[(157.0, 1148.0, &[0.0]), (157.0, 282.0, &[12.0]), (326.0, 1148.0, &[]), (1094.0, 1148.0, &[3.0])]);
    mark(&mut w, [1040.0, 172.0, 1250.0, 297.0]);
    assert_eq!(auto_extract(&mut w)[..2], ["poacee: 3 bars", "sorgho: 3 bars"]);
    w.mode = ToolMode::ErrorBars;
    w.error_bars.base_name = "SD".into();
    w.find_error_bars();
    let found: Vec<String> = w.error_bars.found.clone().unwrap().into_iter().map(|f| f.0).collect();
    assert_eq!(found, ["poacee: 6 error bar ends found.", "sorgho: 6 error bar ends found."]);
}

/// Four series in one ink told apart by their line style: each under its own name, on its own curve, across the plot.
fn dash_coded(path: &str, t: &Value, legend: [f64; 4]) {
    let mut w = xy(path, t);
    mark(&mut w, legend);
    let said = auto_extract(&mut w);
    for s in t["series"].as_array().unwrap() {
        let (read, truth) = read_and_truth(&mut w, s);
        assert!(read.len() > 40, "{}: {said:?}", s["name"]);
        let on = read.iter().filter(|p| {
            let i = truth.iter().position(|q| q[0] >= p[0]).unwrap_or(truth.len() - 1).max(1);
            let (a, b) = (truth[i - 1], truth[i]);
            (p[1] - (a[1] + (p[0] - a[0]) / (b[0] - a[0]) * (b[1] - a[1]))).abs() < 2.5
        });
        assert!(on.count() * 10 >= read.len() * 9, "{} is not on its curve: {said:?}", s["name"]);
        let xs = || read.iter().map(|p| p[0]);
        assert!(xs().fold(f64::MIN, f64::max) - xs().fold(f64::MAX, f64::min) > 9.0, "{} stops short", s["name"]);
    }
}

#[test]
fn four_dash_coded_series_are_read_by_name() {
    dash_coded("samples/xy-dashed-release.png", &json("samples/xy-dashed-release.truth.json"), [716.0, 538.0, 872.0, 634.0]);
}

#[test]
fn the_dotted_line_first_in_the_legend_still_gets_its_own_name() {
    let dir = "rust/fixtures/ui/autoExtract/dashed-reversed";
    let t = json(&format!("{dir}.truth.json"));
    let l = four(&t["legend"]);
    dash_coded(&format!("{dir}.png"), &t, [l[0] - 4.0, l[1] - 4.0, l[2] + 4.0, l[3] + 4.0]);
}

#[test]
fn three_marker_coded_series_in_one_ink_are_read_by_name_and_again() {
    let dir = "rust/fixtures/ui/autoExtract/markers-scatter";
    let t = json(&format!("{dir}.truth.json"));
    let mut w = xy(&format!("{dir}.png"), &t);
    let l = four(&t["legend"]);
    mark(&mut w, [l[0] - 4.0, l[1] - 4.0, l[2] + 4.0, l[3] + 4.0]);
    let mut once = Vec::new();
    for press in 1..=2 {
        let said = auto_extract(&mut w);
        for (i, s) in t["series"].as_array().unwrap().iter().enumerate() {
            let line = said[i].strip_prefix(&format!("{}: ", s["name"].as_str().unwrap())).unwrap_or_else(|| panic!("{said:?}"));
            assert!(line.strip_suffix(" points").is_some_and(|n| n.parse::<usize>().is_ok()), "{said:?}");
        }
        if press == 1 {
            once = names(&w);
        }
        assert_eq!(names(&w), once);
    }
    for s in t["series"].as_array().unwrap() {
        let (read, truth) = read_and_truth(&mut w, s);
        let near = |p: &[f64; 2], q: &[f64; 2]| (p[0] - q[0]).abs() <= 0.06 && (p[1] - q[1]).abs() <= 0.6;
        assert!(truth.iter().filter(|q| read.iter().any(|p| near(p, q))).count() * 10 >= truth.len() * 9, "{}", s["name"]);
        assert!(read.iter().filter(|p| truth.iter().any(|q| near(p, q))).count() * 10 >= read.len() * 9, "{}", s["name"]);
    }
}

#[test]
fn a_contours_printed_labels_are_read_and_offered() {
    let t = json("samples/contour-potential-energy.truth.json");
    let a = |k: &str, f: &str| t["calibration"]["anchors"][k][f].as_f64().unwrap();
    let mut w = open("samples/contour-potential-energy.png", "contour", [a("x1", "px"), a("y2", "py"), a("x2", "px"), a("x1", "py")]);
    walk(
        &mut w,
        &[
            (a("x1", "px"), a("x1", "py"), &[a("x1", "value")]),
            (a("x2", "px"), a("x2", "py"), &[a("x2", "value"), a("y1", "value")]),
            (a("y2", "px"), a("y2", "py"), &[a("y2", "value")]),
        ],
    );
    w.type_color("#222222".into());
    w.run_now(RunKind::FindLines);
    let said = w.extraction.said.summary.clone().unwrap();
    assert!(said.starts_with("7 lines found"), "{said}");
    let mut read: Vec<f64> = (0..w.session.series_count()).filter_map(|i| w.session.get_label_read(i as i64)?.value).collect();
    read.sort_by(f64::total_cmp);
    let printed = [3.0, 4.0, 5.0, 5.0, 6.0, 6.0, 7.0];
    assert!(read.len() >= 5 && read.iter().all(|v| printed.contains(v)), "{read:?} {said}");
}

#[test]
fn a_spider_s_series_are_read_with_its_legend_marked_and_without() {
    let t = json("samples/spider-material-profile.truth.json");
    let series = t["series"].as_array().unwrap();
    for marked in [true, false] {
        let mut w = open("samples/spider-material-profile.png", "spider", [0.0; 4]);
        let anchors = &t["calibration"]["anchors"];
        while w.session.get_repeat_count() < 6 && w.session.add_repeat() {}
        while let Some(step) = w.session.get_current_step() {
            let a = &anchors[&step.key];
            w.canvas_click(a["px"].as_f64().unwrap(), a["py"].as_f64().unwrap());
            for (i, f) in step.value_fields.iter().enumerate() {
                w.value_inputs[i] = if f.key == "name" { a["name"].as_str().unwrap_or("").into() } else { a["value"].to_string() };
            }
            w.confirm_value();
        }
        w.run_calibration();
        if marked {
            mark(&mut w, [667.0, 617.0, 797.0, 680.0]);
        }
        let said = auto_extract(&mut w);
        assert_eq!(w.session.series_count(), 3, "marked: {marked}, {said:?}");
        for s in series {
            let points = s["points"].as_array().unwrap();
            let want: Vec<f64> = points.iter().zip(t["axes"].as_array().unwrap()).map(|(p, a)| p["value"].as_f64().unwrap() / a["max"].as_f64().unwrap()).collect();
            let like = |i: usize| {
                let got = w.session.get_tuple_rows(Some(i))[0].cells.clone();
                got.len() == want.len() && got.iter().zip(&want).zip(t["axes"].as_array().unwrap()).all(|((g, w), a)| g.is_some_and(|g| (g / a["max"].as_f64().unwrap() - w).abs() < 0.02))
            };
            let i = (0..3).find(|&i| like(i)).unwrap_or_else(|| panic!("marked: {marked}, no series reads {}: {:?}", s["name"], (0..3).map(|i| w.session.get_tuple_rows(Some(i))[0].cells.clone()).collect::<Vec<_>>()));
            if marked {
                assert_eq!(names(&w)[i], s["name"].as_str().unwrap());
            }
        }
    }
}

/// docs/v3.3-mosaic-cases.md: the legend gives the series their names, and the columns take those printed over them.
#[test]
fn a_mosaic_is_read_by_its_legend_and_its_columns_are_named() {
    let t = json("samples/mosaic-packaging-market.truth.json");
    let a = |k: &str, f: &str| t["calibration"]["anchors"][k][f].as_f64().unwrap();
    let mut w = open("samples/mosaic-packaging-market.png", "mosaic", [a("x1", "px") - 3.0, a("y2", "py") - 3.0, a("x2", "px") + 3.0, a("x1", "py") + 3.0]);
    walk(
        &mut w,
        &[(a("x1", "px"), a("x1", "py"), &[0.0]), (a("x2", "px"), a("x2", "py"), &[100.0, 0.0]), (a("y2", "px"), a("y2", "py"), &[100.0])],
    );
    mark(&mut w, [784.0, 86.0, 886.0, 173.0]);
    auto_extract(&mut w);
    let m = w.session.get_mosaic();
    assert_eq!(m.strips.iter().map(|s| s.name.as_deref().unwrap_or("-")).collect::<Vec<_>>(), ["Europe", "Asia", "Americas", "Africa"]);
    let infos = w.session.get_dataset_infos();
    assert_eq!(infos.iter().map(|d| (d.name.as_str(), d.point_count)).collect::<Vec<_>>(), [("Paper", 8), ("Plastics", 8), ("Glass", 8), ("Metal", 8)]);
}

#[test]
fn bubbles_are_read_by_their_legend_and_sized_by_their_key() {
    let t = json("samples/bubble-catalyst-screening.truth.json");
    let a = |k: &str, f: &str| t["calibration"]["anchors"][k][f].as_f64().unwrap();
    let mut w = open("samples/bubble-catalyst-screening.png", "bubble", [a("x1", "px"), a("y2", "py"), a("x2", "px"), a("x1", "py")]);
    walk(
        &mut w,
        &[(a("x1", "px"), a("x1", "py"), &[100.0]), (a("x2", "px"), a("x2", "py"), &[320.0, 0.0]), (a("y2", "px"), a("y2", "py"), &[100.0])],
    );
    mark(&mut w, [748.0, 48.0, 865.0, 119.0]);
    w.run_now(RunKind::ReadSizeKey([748.0, 207.0, 137.0, 168.0]));
    assert_eq!(w.session.get_size_key().iter().map(|k| k.value).collect::<Vec<_>>(), [Some(100.0), Some(400.0), Some(800.0)], "{:?}", w.calib.refusal);
    auto_extract(&mut w);
    let infos = w.session.get_dataset_infos();
    assert_eq!(infos.iter().map(|d| (d.name.as_str(), d.point_count)).collect::<Vec<_>>(), [("Zeolites", 5), ("Oxides", 5), ("Carbons", 5)], "{:?}", w.extraction.said.auto);
    let (mut worst, scale) = (0.0f64, w.session.size_scale().unwrap());
    for (s, want) in t["series"].as_array().unwrap().iter().enumerate() {
        for p in want["points"].as_array().unwrap() {
            let v = |k: &str| p[k].as_f64().unwrap();
            let at = |q: &plottracer_core::model::dataset::PixelPoint| w.session.get_axes().unwrap().pixel_to_data(q.x, q.y);
            let i = w.session.all_series()[s].all_points().iter().position(|q| (at(q)[0] - v("x")).abs() < 0.5 && (at(q)[1] - v("y")).abs() < 0.4).unwrap_or_else(|| panic!("no {p}"));
            worst = worst.max((scale.size(w.session.bubble_diameter(s as i64, i as i64).unwrap()) - v("size")).abs() / v("size"));
        }
    }
    // half a pixel of a diameter of 14 is seven percent of its area
    assert!(worst < 0.1, "a size is {worst} of itself off");
}
