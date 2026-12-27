//! An agent that sends anything: calls of every tool with arguments by chance. Each is answered, none ends the
//! program, undo gives the figure back as it was, and nothing it can do makes work that is only on the screen pass
//! for saved.

use crate::app::PlotTracerApp;
use crate::mcp::args::Args;
use crate::mcp::golden::{carried_out, cases, started};
use crate::mcp::reply::Content;
use serde_json::{json, Value};

struct Chance(u64);

impl Chance {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 24) as usize % n
    }
}

fn number(c: &mut Chance) -> Value {
    match c.below(12) {
        0 => json!(-1),
        1 => json!(1e300),
        2 => json!(-1e300),
        3 => json!(1e-300),
        4 => json!(0),
        5 => json!(18446744073709551615u64),
        6 => json!(1.5),
        7 => json!(9007199254740993i64),
        _ => json!(c.below(500)),
    }
}

/// A value of this shape; now and then of another.
fn value(schema: &Value, c: &mut Chance) -> Value {
    if c.below(14) == 0 {
        return [json!(null), json!("x"), json!([]), json!({}), json!(true), json!([[]]), json!("\u{0}\r\n\u{202e}"), json!(-0.0)][c.below(8)].clone();
    }
    if let Some(e) = schema["enum"].as_array() {
        return e[c.below(e.len())].clone();
    }
    let kind = match &schema["type"] {
        Value::Array(a) => a[c.below(a.len())].as_str().unwrap_or(""),
        k => k.as_str().unwrap_or(""),
    };
    match kind {
        "object" => Value::Object(schema["properties"].as_object().into_iter().flatten().filter_map(|(k, s)| (c.below(8) > 0).then(|| (k.clone(), value(s, c)))).collect()),
        "array" => (0..c.below(6)).map(|_| value(&schema["items"], c)).collect(),
        "integer" if c.below(3) > 0 => json!(1 + c.below(4)),
        "number" | "integer" => number(c),
        "boolean" => json!(c.below(2) == 0),
        "string" => json!((["#ff0000", "a", "Series 1", "../x", "xy", "csv"])[c.below(6)]),
        _ => json!(null),
    }
}

#[test]
fn any_arguments_are_answered_and_undone() {
    let tools = crate::mcp::bridge::tools().as_array().unwrap().clone();
    let runs = cases("run");
    let mut asked = 0;
    let start = web_time::Instant::now();
    for seed in 1.. {
        if start.elapsed().as_secs() >= 10 {
            break;
        }
        let mut c = Chance(seed * 0x9e37_79b9 + 1);
        let run = &runs[c.below(runs.len())]["input"];
        let mut app = started(run);
        app.settings.now.agent_may_calibrate = true;
        let before = app.w.session.capture_state();
        let mut log = Vec::new();
        for _ in 0..12 {
            let t = &tools[c.below(tools.len())];
            let args = value(&t["inputSchema"], &mut c);
            let name = t["name"].as_str().unwrap();
            // read before they reach this; the axes' run needs its models
            if matches!(name, "open_figure" | "list_folder" | "detect_axes" | "undo") {
                continue;
            }
            log.push(format!("{name} {args}"));
            asked += 1;
            let said = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if name == "point_out" {
                    return app.agent_marks(&Args::new(args.clone())).map(|_| ()).is_ok();
                }
                let Some(stage) = app.agent_do(name, Args::new(args.clone())) else { return true };
                !carried_out(&mut app, stage).content.is_empty()
            }));
            assert!(said.is_ok(), "seed {seed} of {}: panicked at\n{}", run["name"], log.join("\n"));
        }
        if app.w.session.get_config().id == run["config"].as_str().unwrap() {
            while app.w.can_undo() {
                app.w.undo();
            }
            // the capture starts the history again
            if !log.iter().any(|l| l.starts_with("capture") || l.starts_with("calibrate")) && app.w.session.capture_state().plot_data != before.plot_data {
                // back at the empty figure `started` began from
                assert!(app.w.session.get_data_points().is_empty(), "seed {seed}: {}", log.join("\n"));
            }
        }
    }
    assert!(asked > 500, "{asked}");
}

fn exported(app: &mut PlotTracerApp, args: Value) -> String {
    let stage = app.agent_do("export", Args::new(args)).unwrap();
    let said = carried_out(app, stage);
    said.content.iter().filter_map(|c| if let Content::Text(t) = c { Some(t.as_str()) } else { None }).collect::<Vec<_>>().join("\n")
}

/// Otherwise an agent saves one series, opens the next figure, and the person's other series are gone.
#[test]
fn one_series_of_several_saved_is_not_the_work_saved() {
    let dir = std::env::temp_dir().join(format!("plottracer-one-series-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = started(&cases("run").iter().find(|c| c["input"]["name"] == "lines").unwrap()["input"]);
    assert!(app.w.session.series_count() > 1 && app.w.is_dirty());
    *app.agents.allowed_mut() = crate::mcp::folder::Allowed { folder: dir.display().to_string(), may_save: true };
    let said = exported(&mut app, json!({ "format": "csv", "series": 1, "save_as": "one.csv" }));
    assert!(said.contains("Saved to"), "{said}");
    assert!(app.w.is_dirty(), "the other series are in no file");
    exported(&mut app, json!({ "format": "csv", "save_as": "all.csv" }));
    assert!(!app.w.is_dirty());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_agent_asks_for_one_table_at_common_x_values_and_is_told_what_it_is() {
    let mut app = started(&cases("run").iter().find(|c| c["input"]["name"] == "lines").unwrap()["input"]);
    let all = exported(&mut app, json!({ "format": "csv", "x_values": "every_series" }));
    assert!(all.contains("One table at common X values") && all.contains("not the recorded points themselves"), "{all}");
    let table = |said: &str| said.lines().skip_while(|l| !l.starts_with("X,")).map(|l| l.split(',').count()).collect::<Vec<_>>();
    let want = 1 + app.w.session.all_series().iter().filter(|s| s.get_count() > 0).count();
    assert!(table(&all).len() > 2 && table(&all).iter().all(|n| *n == want), "{all}");
    let of = exported(&mut app, json!({ "format": "csv", "x_values_of": 1 }));
    assert!(table(&of).len() > 1 && table(&of).iter().all(|n| *n == want), "{of}");
    assert_eq!(app.w.export_x, Default::default(), "the person's own choice stands");
    for wrong in [json!({ "format": "csv", "x_step": 0 }), json!({ "format": "csv", "x_step": 1, "x_values": "every_series" }), json!({ "format": "csv", "x_values": "some" })] {
        let stage = app.agent_do("export", Args::new(wrong.clone())).unwrap();
        assert!(carried_out(&mut app, stage).refused, "{wrong}");
    }
    assert!(!exported(&mut app, json!({ "format": "csv" })).contains("common X"));
}

#[test]
fn an_agent_adds_a_graph_and_goes_between_the_two() {
    let mut app = started(&cases("run").iter().find(|c| c["input"]["name"] == "lines").unwrap()["input"]);
    let kind = app.w.config_id.clone();
    let points: usize = app.w.graph_points(0);
    let told = |app: &mut PlotTracerApp, tool: &str, args: Value| {
        let stage = app.agent_do(tool, Args::new(args)).unwrap();
        let said = carried_out(app, stage);
        let words = said.content.iter().filter_map(|c| if let Content::Text(t) = c { Some(t.as_str()) } else { None }).collect::<String>();
        (said.refused, words)
    };
    assert!(told(&mut app, "go_to_graph", json!({ "graph": 1 })).0, "there is one graph");
    assert!(told(&mut app, "add_graph", json!({ "type": kind, "axes": "some" })).0);
    let (refused, said) = told(&mut app, "add_graph", json!({ "type": kind, "axes": "same" }));
    assert!(!refused && said.contains("\"Graph 2\"") && said.contains("It is calibrated"), "{said}");
    // a graph not calibrated in hand: the picture is still under the first one, and is not cut
    let picture = app.w.image.clone().unwrap();
    assert!(!told(&mut app, "add_graph", json!({ "type": kind, "axes": "own" })).0 && !app.w.session.is_calibrated());
    let (refused, said) = told(&mut app, "capture_figure", json!({ "region": { "x": 10, "y": 10, "width": 100, "height": 100 } }));
    assert!(refused && std::sync::Arc::ptr_eq(&picture, app.w.image.as_ref().unwrap()), "{said}");
    assert!(!told(&mut app, "undo", json!({})).0);
    let state = crate::mcp::state::describe_state(&app.agent_facts());
    assert!(state.contains("[2] \"Graph 2\"") && state.contains("in hand"), "{state}");
    let (refused, said) = told(&mut app, "go_to_graph", json!({ "graph": "Graph 1" }));
    assert!(!refused && app.w.graphs.active == 0, "{said}");
    assert_eq!(app.w.graph_points(0), points);
    // going to a graph is no change of the figure: its own last step can still be taken back
    let (refused, said) = told(&mut app, "undo", json!({}));
    assert!(!refused && !app.w.graphs.several(), "{said}");
}

#[test]
fn names_and_sentences_too_long_to_show_are_refused() {
    let mut app = started(&cases("run").iter().find(|c| c["input"]["name"] == "lines").unwrap()["input"]);
    let long = "x".repeat(900_000);
    for (tool, args) in [("add_series", json!({ "name": long })), ("rename_series", json!({ "series": 1, "name": long }))] {
        let stage = app.agent_do(tool, Args::new(args)).unwrap();
        assert!(carried_out(&mut app, stage).refused, "{tool}");
    }
    assert!(app.agent_marks(&Args::new(json!({ "marks": [{ "at": { "x": 1, "y": 1 }, "say": long }] }))).is_err());
}
