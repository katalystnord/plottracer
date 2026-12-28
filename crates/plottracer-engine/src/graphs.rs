//! Several graphs on one figure (`docs/v3.2-graphs-cases.md`). A graph is one set of axes: a graph type, its
//! calibration and the series read on it. Here is what two graphs can share, and what a file says about them.

use crate::axes_type_configs::{AxesKind, AxesTypeConfig};
use crate::table_formats::TableSection;
use plottracer_core::model::plot_data_format::Json;
use serde_json::Value;

/// What a new graph takes from the one it is added beside.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SharedAxes {
    /// Nothing: an inset, a panel.
    #[default]
    None,
    /// The X axis, or the axis the categories stand on; its values are on an axis of its own.
    Along,
    Both,
}

/// The steps of a type's two axes: the one its values are read on, and the one they stand along.
fn axis_steps(c: &AxesTypeConfig) -> Option<([&'static str; 2], [&'static str; 2])> {
    let keys: Vec<&str> = c.fixed_steps.iter().map(|s| &*s.key).collect();
    match keys.as_slice() {
        ["x1", "x2", "y1", "y2"] => Some((["y1", "y2"], ["x1", "x2"])),
        ["p1", "p2", "c1", "c2"] => Some((["p1", "p2"], ["c1", "c2"])),
        ["v1", "v2", "c1", "c2"] => Some((["v1", "v2"], ["c1", "c2"])),
        _ => None,
    }
}

/// What a graph of type `to` calls each step of a graph of type `from`, for the axes the two share. None: they have
/// no axis in common.
pub(crate) fn shared_steps(from: &AxesTypeConfig, to: &AxesTypeConfig, shared: SharedAxes) -> Option<Vec<(&'static str, &'static str)>> {
    if shared == SharedAxes::None || from.axes_kind != to.axes_kind {
        return None;
    }
    let ((from_values, from_along), (to_values, to_along)) = (axis_steps(from)?, axis_steps(to)?);
    let along = from_along.into_iter().zip(to_along);
    Some(match shared {
        SharedAxes::Both => from_values.into_iter().zip(to_values).chain(along).collect(),
        _ => along.collect(),
    })
}

/// The breaks an axis can have: the option that says there is one, its three steps, and whether it is on the axis the
/// values are read on.
pub(crate) const BREAKS: [(&str, [&str; 3], bool); 3] = [
    ("isBrokenX", ["xbreak", "xpast1", "xpast2"], false),
    ("isBrokenY", ["ybreak", "ypast1", "ypast2"], true),
    ("isBroken", ["bbreak", "bpast1", "bpast2"], true),
];

/// Is this an option of the axis the values are read on, one that says how its numbers run?
pub(crate) fn of_value_axis(option: &str) -> bool {
    matches!(option, "isLogY" | "isLog") || BREAKS.iter().any(|b| b.0 == option && b.2)
}

/// Can a graph of type `to` stand on axes of a graph of type `from`?
pub fn can_share_axes(from: &AxesTypeConfig, to: &AxesTypeConfig) -> bool {
    shared_steps(from, to, SharedAxes::Along).is_some()
}

/// The words for the axes a type of this kind can share: (the shared one, the one of its own).
pub fn axis_words(c: &AxesTypeConfig) -> (&'static str, &'static str) {
    if c.axes_kind == AxesKind::Bar { ("category axis", "value axis") } else { ("X axis", "Y axis") }
}

/// Which picture a graph stands on, as the project file says it: figures that name the same picture are the graphs of
/// one figure. A PlotTracer from before 3.2 does not read this and shows each as a figure of its own.
#[derive(Debug, Clone, PartialEq)]
pub struct GraphPlace {
    /// The number of the picture in the document, from 0.
    pub picture: usize,
    /// The figure's own name, where there are several figures.
    pub figure: Option<String>,
    pub name: String,
}

impl GraphPlace {
    pub fn to_json(&self) -> Json {
        let mut o = Json::obj();
        o.set("picture", Json::Num(self.picture as f64));
        if let Some(f) = &self.figure {
            o.set("figure", Json::Str(f.clone()));
        }
        o.set("name", Json::Str(self.name.clone()));
        o
    }

    pub fn from_value(v: Option<&Value>) -> Option<GraphPlace> {
        let text = |k: &str| v?.get(k)?.as_str().filter(|t| !t.trim().is_empty()).map(str::to_string);
        Some(GraphPlace { picture: usize::try_from(v?.get("picture")?.as_u64()?).ok()?, figure: text("figure"), name: text("name")? })
    }
}

/// One graph's tables as part of a file that holds several graphs: each is titled by its graph.
pub fn titled_by_graph(graph: &str, sections: Vec<TableSection>) -> Vec<TableSection> {
    let titled = |s: TableSection| {
        let title = s.title.filter(|t| !t.is_empty()).map_or_else(|| graph.to_string(), |t| format!("{graph}: {t}"));
        TableSection { title: Some(title), ..s }
    };
    sections.into_iter().map(titled).collect()
}

/// The JSON of several graphs: (name, graph type, that graph's own export).
pub fn graphs_json(graphs: &[(String, String, String)]) -> String {
    let one = |(name, kind, export): &(String, String, String)| {
        let mut o = Json::obj();
        o.set("graph", Json::Str(name.clone()));
        o.set("graphType", Json::Str(kind.clone()));
        o.set("data", serde_json::from_str(export).map_or(Json::Null, |v: Value| Json::from_value(&v)));
        o
    };
    let mut doc = Json::obj();
    doc.set("graphs", Json::Arr(graphs.iter().map(one).collect()));
    crate::csv_export::stringify_pretty(&doc)
}
