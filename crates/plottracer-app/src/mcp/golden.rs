//! What an agent is answered, compared word for word with what the web app's own code answers the same calls
//! (`rust/golden/gen/app_agent_doing.gen.ts`).

use crate::app::PlotTracerApp;
use crate::mcp::args::Args;
use crate::mcp::marks;
use crate::mcp::reply::{Content, Reply, Stage};
use crate::mcp::state::{describe_state, plan_view, CalibPoint, FigureFacts, GraphType, MarksUp, Region, ScreenTool};
use crate::raster::Raster;
use plottracer_engine::line_edits::LinePoint;
use serde_json::{json, Value};
use std::sync::Arc;

pub fn cases(of: &str) -> Vec<Value> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../golden/data/app_agent_doing.json");
    let all: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    all["cases"].as_array().unwrap().iter().filter(|c| c["fn"] == of).cloned().collect()
}

pub fn started(run: &Value) -> PlotTracerApp {
    let mut app = PlotTracerApp::default();
    app.w.change_type(run["config"].as_str().unwrap());
    app.w.open_image(Arc::new(Raster { rgba: vec![255; 500 * 300 * 4], width: 500, height: 300 }), "fig.png".into());
    app.w.figure_captured = true;
    for c in run["clicks"].as_array().unwrap() {
        app.w.session.handle_calibration_click(c[0].as_f64().unwrap(), c[1].as_f64().unwrap());
        let values: Vec<String> = c[2].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
        app.w.session.confirm_calibration_values(&values);
    }
    if !run["clicks"].as_array().unwrap().is_empty() {
        assert!(app.w.session.run_calibration());
    }
    let point = |p: &Value| LinePoint { x: p[0].as_f64().unwrap(), y: p[1].as_f64().unwrap(), role: None, meta: None };
    if let Some(lines) = run["lines"].as_array() {
        let lines: Vec<Vec<LinePoint>> = lines.iter().map(|l| l.as_array().unwrap().iter().map(point).collect()).collect();
        app.w.session.add_found_lines(&lines);
    }
    app.w.commit();
    app
}

pub fn carried_out(app: &mut PlotTracerApp, stage: Stage) -> Reply {
    let ctx = egui::Context::default();
    let mut stage = stage;
    loop {
        match stage {
            Stage::Done(r) => return r,
            Stage::Wait { mut ready, then, .. } => {
                let start = web_time::Instant::now();
                while !ready(app) {
                    // the window does this every frame
                    app.w.follow_run(|| {});
                    assert!(start.elapsed().as_secs() < 60, "waits for what never comes");
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                stage = then(app, &ctx);
            }
        }
    }
}

/// What the web app says where this one has more: the Map type is Area here, and exports GeoJSON.
fn as_the_web_app(text: &str) -> String {
    text.replace("map (Area)", "map (Map)").replace(" mosaic (Mosaic),", "").replace(" bubble (Bubble),", "").replace(" forest (Forest plot),", "").replace("csv, tsv, json, geojson.", "csv, tsv, json.")
}

#[test]
fn every_call_is_answered_as_the_web_app_answers_it() {
    let mut wrong = Vec::new();
    let mut asked = 0;
    for c in cases("run") {
        let run = &c["input"];
        let mut app = started(run);
        for (call, want) in run["calls"].as_array().unwrap().iter().zip(c["output"]["answers"].as_array().unwrap()) {
            let name = call[0].as_str().unwrap();
            let stage = app.agent_do(name, Args::new(call[1].clone())).unwrap_or_else(|| panic!("no tool {name}"));
            let got = carried_out(&mut app, stage);
            let content: Vec<Value> = got.content.iter().map(|c| if let Content::Text(t) = c { json!(as_the_web_app(t)) } else { json!("[picture]") }).collect();
            let got = json!({ "refused": got.refused, "content": content });
            asked += 1;
            if got != *want {
                wrong.push(format!("{} {call}\n  got  {got}\n  want {want}", run["name"]));
            }
        }
        let points: Vec<Vec<[f64; 2]>> = app.w.session.all_series().iter().map(|d| d.all_points().iter().map(|p| [p.x, p.y]).collect()).collect();
        let want: Vec<Vec<[f64; 2]>> = serde_json::from_value(c["output"]["points"].clone()).unwrap();
        if points != want {
            wrong.push(format!("{}: the points left\n  got  {points:?}\n  want {want:?}", run["name"]));
        }
    }
    assert!(asked > 100, "{asked}");
    assert!(wrong.is_empty(), "{} of {asked}:\n{}", wrong.len(), wrong.join("\n"));
}

fn lines() -> PlotTracerApp {
    started(&cases("run").iter().find(|c| c["input"]["name"] == "lines").unwrap()["input"])
}

#[test]
fn pointing_reads_and_answers_the_same() {
    let app = lines();
    for c in cases("point_out") {
        let got = match app.agent_marks(&Args::new(c["input"]["args"].clone())) {
            Err(e) => json!({ "error": e }),
            Ok(m) => {
                let s = marks::strip_text(&m);
                json!({ "text": marks::point_out_result(&m), "strip": { "head": s.head, "items": s.items, "hint": s.hint } })
            }
        };
        assert_eq!(got, c["output"], "{}", c["input"]["name"]);
    }
}

#[test]
fn a_view_is_planned_the_same() {
    for c in cases("plan") {
        let i = &c["input"];
        let region = i[2].is_object().then(|| crate::mcp::args::read_region(&i[2]).unwrap());
        match plan_view(i[0].as_f64().unwrap(), i[1].as_f64().unwrap(), region, i[3].as_f64()) {
            Err(e) => assert_eq!(json!({ "error": e }), c["output"], "{i}"),
            Ok(p) => {
                let o = &c["output"];
                let n = |k: &str| o[k].as_f64().unwrap_or_else(|| panic!("{k} of {o}"));
                assert_eq!((p.x, p.y, p.width, p.height, p.scale), (n("x"), n("y"), n("width"), n("height"), n("scale")), "{i}");
                assert_eq!((p.out_width as f64, p.out_height as f64, p.note.as_deref()), (n("outWidth"), n("outHeight"), o["note"].as_str()), "{i}");
            }
        }
    }
}

#[test]
fn the_state_is_described_the_same() {
    let app = lines();
    for c in cases("state") {
        let name = c["input"].as_str().unwrap();
        let mut f = app.agent_facts();
        f.tip = Some("Click a point.".into());
        f.figure = Some(FigureFacts { name: Some("paper.pdf".into()), width: 900.0, height: 700.0, page: Some((2, 5)) });
        f.figure_kind = Some("This figure is a picture.".into());
        f.by_agent = true;
        f.places = vec![("bridge".into(), [10.4, 20.6], "A gap was bridged.".into())];
        f.working = Some("Working mode: automatic.".into());
        f.measurements = vec![("distance".into(), "300 px".into(), Some("set a scale for real units".into())), ("slope".into(), "slope 2".into(), None)];
        f.measure_scale = Some("1 px = 0.1 mm".into());
        f.calibration = vec![CalibPoint { label: "X1".into(), px: 100.04, py: 250.0, values: vec![("X1".into(), "0".into())] }, CalibPoint { label: "Y2".into(), px: 100.0, py: 100.0, values: vec![] }];
        f.screen_tools = vec![
            ScreenTool { name: "Pan".into(), ..Default::default() },
            ScreenTool { name: "Data extraction".into(), choices: vec!["Place points".into()], greyed_choices: vec![("Find lines".into(), "no.".into())], ..Default::default() },
            ScreenTool { name: "Curve Fit".into(), greyed: Some("Curve Fit (8)".into()), ..Default::default() },
        ];
        f.data_area = Some(Some(Region { x: 1.0, y: 2.0, width: 30.0, height: 40.0 }));
        f.legend = Some(Some(Region { x: 5.0, y: 6.0, width: 7.0, height: 8.0 }));
        f.names_offered = vec!["A".into(), "B".into()];
        f.marks = Some(MarksUp { count: 2, up: true });
        match name {
            "marks-down" => {
                f.marks = Some(MarksUp { count: 1, up: false });
                (f.challenge, f.by_agent) = (true, false);
                (f.legend, f.data_area) = (Some(None), Some(None));
                (f.names_offered, f.measurements, f.measure_scale, f.places) = (vec![], vec![], None, vec![]);
            }
            "uncaptured" => {
                (f.captured, f.calibrated, f.marks) = (Some(false), false, None);
                (f.calibration, f.series) = (vec![], vec![]);
                f.step = Some((0, 4, "X1".into()));
            }
            "walking" => {
                (f.calibrated, f.marks, f.legend, f.data_area) = (false, None, Some(None), Some(None));
                f.step = Some((1, 4, "X2".into()));
                f.graph_types = vec![GraphType { id: "xy".into(), label: "XY".into(), suggested: true }];
            }
            "nothing" => {
                (f.figure, f.captured, f.calibrated, f.marks, f.working, f.figure_kind) = (None, Some(false), false, None, None, None);
                (f.calibration, f.screen_tools) = (vec![], vec![]);
            }
            _ => {}
        }
        assert_eq!(as_the_web_app(&describe_state(&f)), c["output"].as_str().unwrap(), "{name}");
    }
}

#[test]
fn the_tools_offered_are_the_web_apps_and_one_of_our_own() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../golden/data/app_agent_tools.json");
    let all: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    // as text, so that the order of the keys counts too
    let mut tools = crate::mcp::bridge::tools().clone();
    crate::mcp::bridge::only_the_web_apps(tools.as_array_mut().unwrap());
    assert_eq!(tools.to_string(), all["cases"][0]["output"].to_string());
}

/// Case 13 of docs/v3.3-area-cases.md.
#[test]
fn an_agent_draws_an_area_with_a_hole_and_reads_its_measures() {
    let mut app = started(&json!({ "config": "map", "clicks": [[100, 250, []], [200, 250, ["50"]]], "lines": null }));
    let ask = |app: &mut PlotTracerApp, name: &str, args: Value| {
        let stage = app.agent_do(name, Args::new(args)).unwrap();
        let r = carried_out(app, stage);
        let said = r.content.iter().filter_map(|c| if let Content::Text(t) = c { Some(t.as_str()) } else { None }).collect::<String>();
        (r.refused, said)
    };
    let square = |x: i32, side: i32| json!([{ "x": x, "y": x }, { "x": x + side, "y": x }, { "x": x + side, "y": x + side }, { "x": x, "y": x + side }]);
    let (refused, said) = ask(&mut app, "set_shape", json!({ "series": 1, "another_ring": true }));
    assert!(refused && said.contains("no area yet"), "{said}");
    assert!(!ask(&mut app, "set_shape", json!({ "series": 1, "shape": "area" })).0);
    ask(&mut app, "place_points", json!({ "series": 1, "points": square(50, 100) }));
    let (refused, said) = ask(&mut app, "set_shape", json!({ "series": 1, "another_ring": true }));
    assert!(!refused && said.contains("Area 2500"), "half a unit to the pixel: {said}");
    ask(&mut app, "place_points", json!({ "series": 1, "points": square(80, 20) }));
    let said = describe_state(&app.agent_facts());
    assert!(said.contains("an area of 8 vertices (area 2400.00"), "{said}");
    let (_, said) = ask(&mut app, "export", json!({ "format": "geojson" }));
    let j: Value = serde_json::from_str(&said[said.find('{').unwrap()..=said.rfind('}').unwrap()]).unwrap();
    assert_eq!(j["features"][0]["geometry"]["coordinates"].as_array().unwrap().len(), 2, "{said}");
}

/// Case 10 of docs/v3.3-bubble-cases.md.
#[test]
fn an_agent_gives_the_size_key_and_reads_sizes() {
    let mut app = started(&json!({ "config": "bubble", "clicks": [[100, 250, ["0"]], [200, 250, ["10"]], [100, 250, ["0"]], [100, 150, ["10"]]], "lines": null }));
    let ask = |app: &mut PlotTracerApp, name: &str, args: Value| {
        let stage = app.agent_do(name, Args::new(args)).unwrap();
        let r = carried_out(app, stage);
        r.content.iter().filter_map(|c| if let Content::Text(t) = c { Some(t.as_str()) } else { None }).collect::<String>()
    };
    app.w.session.add_bubble(150.0, 200.0, Some(20.0), None);
    let said = ask(&mut app, "list_points", json!({ "series": 1 }));
    assert!(said.contains("(5, 5, 20)") && said.contains("diameter in pixels"), "{said}");
    // no circle on this blank figure
    let said = ask(&mut app, "mark_size_key", json!({ "region": { "x": 10, "y": 10, "width": 60, "height": 60 } }));
    assert!(said.contains("No circles"), "{said}");
    app.w.session.set_size_key(&[plottracer_core::model::plot_data_format::KeyBubble { x: 20.0, y: 20.0, diameter: 10.0, value: Some(100.0) }]);
    let said = ask(&mut app, "list_points", json!({ "series": 1 }));
    assert!(said.contains("(5, 5, 400)") && said.contains("by the size key"), "{said}");
}

/// Case 12 of docs/v3.4-bands-cases.md.
#[test]
fn an_agent_finds_the_band_around_a_line_under_the_name_it_gives() {
    let mut app = started(&json!({ "config": "xy", "clicks": [[50, 250, ["0"]], [250, 250, ["10"]], [50, 250, ["0"]], [50, 50, ["10"]]], "lines": null }));
    let ask = |app: &mut PlotTracerApp, args: Value| {
        let stage = app.agent_do("find_error_bars", Args::new(args)).unwrap();
        let r = carried_out(app, stage);
        (r.refused, r.content.iter().filter_map(|c| if let Content::Text(t) = c { Some(t.as_str()) } else { None }).collect::<String>())
    };
    // a blue line at 150, and its tint 20 px to either side
    let mut img = (**app.w.image.as_ref().unwrap()).clone();
    let (w, h) = (img.width, img.height);
    let mut rgba = vec![255u8; w * h * 4];
    for y in 130..170 {
        for x in 60..240 {
            let c: [u8; 4] = if (149..151).contains(&y) { [31, 119, 180, 255] } else { [199, 221, 236, 255] };
            rgba[(y * w + x) * 4..][..4].copy_from_slice(&c);
        }
    }
    img.rgba = rgba.into();
    app.w.image = Some(std::sync::Arc::new(img));
    let (refused, said) = ask(&mut app, json!({ "name": "95% CI" }));
    assert!(refused && said.contains("at least one point"), "{said}");
    for x in (70..=230).step_by(20) {
        app.w.session.add_data_point(f64::from(x), 150.0).unwrap();
    }
    app.w.commit();
    assert!(ask(&mut app, json!({ "name": " " })).0);
    let (refused, said) = ask(&mut app, json!({ "name": "95% CI" }));
    assert!(!refused && said.contains("both edges of its band at 9 of 9 points"), "{said}");
    assert_eq!(app.w.error_bars.base_name, "", "the card keeps what the person typed");
    let stage = app.agent_do("export", Args::new(json!({ "format": "csv" }))).unwrap();
    let r = carried_out(&mut app, stage);
    let csv = r.content.iter().filter_map(|c| if let Content::Text(t) = c { Some(t.as_str()) } else { None }).collect::<String>();
    assert!(csv.contains("95% CI upper") && csv.contains("95% CI lower"), "{csv}");
}

/// Case 20 of docs/v3.3-bubble-cases.md.
#[test]
fn an_agent_is_given_names_and_told_what_each_number_of_a_bubble_is() {
    let mut app = started(&json!({ "config": "bubble", "clicks": [[100, 250, ["0"]], [200, 250, ["10"]], [100, 250, ["0"]], [100, 150, ["10"]]], "lines": null }));
    let w = &mut app.w;
    w.session.set_option("yIsCategory", "true");
    w.session.set_calibration_values("y2", &["3".into()]);
    w.run_calibration();
    assert!(w.session.is_calibrated(), "{:?}", w.session.get_calibration_error());
    w.session.set_axis_name(1, 1, "Autophagy");
    for y in [200.0, 250.0] {
        w.session.add_bubble(150.0, y, Some(20.0), None);
    }
    let stage = app.agent_do("list_points", Args::new(json!({ "series": 1 }))).unwrap();
    let said: String = carried_out(&mut app, stage).content.iter().filter_map(|c| if let Content::Text(t) = c { Some(t.as_str()) } else { None }).collect();
    assert!(said.contains("Each bubble: X, Y, Diameter (px).") && said.contains("(5, \"Autophagy\", 20)") && said.contains("(5, 1, 20)"), "{said}");
}
