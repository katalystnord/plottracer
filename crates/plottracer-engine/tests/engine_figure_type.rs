mod common;
use common::*;
use plottracer_engine::figure_type::*;
use serde_json::{json, Value};

fn nums(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(num).collect()
}

#[test]
fn matches_the_typescript() {
    // exact: V8's exp (find_lines::geom::js) and the same summation order
    replay("engine_figure_type", 0.0, |c| match c.fn_name.as_str() {
        "suggestGraphType" => {
            let s = suggest_graph_type(&TODAYS, &nums(&c.input[0]), &nums(&c.input[1]));
            Some(json!({ "type": s.type_id, "confidence": enc(s.confidence) }))
        }
        _ => None,
    });
}

#[test]
fn a_type_only_our_own_model_knows_is_suggested_over_any_chart() {
    let mut docling = vec![0.0; DOCLING_LABELS.len()];
    docling[4] = 9.0; // a line chart, says Docling
    for (i, (label, _)) in OWN.labels.iter().enumerate() {
        let mut own = vec![0.0; OWN.labels.len()];
        own[i] = 9.0;
        let want = match *label {
            "chart" => Some("xy"),
            "other" => None,
            l => Some(l),
        };
        assert_eq!(suggest_graph_type(&OWN, &own, &docling).type_id, want, "{label}");
    }
}

/// 3.8: xy is one type, and which of its two looks a figure has is still said.
#[test]
fn a_scatter_plot_and_a_line_chart_are_told_apart() {
    let at = |label: &str| DOCLING_LABELS.iter().position(|l| *l == label).unwrap();
    let of = |scatter: f64, line: f64| {
        let mut docling = vec![0.0; DOCLING_LABELS.len()];
        (docling[at("scatter_plot")], docling[at("line_chart")]) = (scatter, line);
        suggest_graph_type(&OWN, &vec![0.0; OWN.labels.len()], &docling).scatter
    };
    assert!(of(9.0, 1.0) > 0.99 && of(1.0, 9.0) < 0.01 && (of(4.0, 4.0) - 0.5).abs() < 1e-12);
    assert_eq!(suggest_graph_type(&OWN, &[], &[]).scatter, 0.0, "nothing was said");
}

#[test]
fn every_type_it_can_suggest_is_one_the_app_has() {
    for (label, _) in OWN.labels.iter().filter(|(l, _)| !matches!(*l, "chart" | "other")) {
        assert!(plottracer_engine::axes_type_configs::config_by_id(label).is_some(), "{label}");
    }
}
