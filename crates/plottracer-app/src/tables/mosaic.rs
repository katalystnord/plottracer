//! A mosaic's table: one row for each column of the chart, how wide it is, and how high each series' tile in it is, as a
//! bar chart's table has a row for each category.

use super::{Body, Cell, Column, Head, Ink, Sheet, Target};
use crate::format::fmt_value;
use crate::table_actions::NameOf;
use egui::Align;
use plottracer_core::model::display_precision::make_display_rounder;
use plottracer_engine::calibration_session::CalibrationSession;
use plottracer_engine::spreadsheet_model::SpreadsheetSession;

pub(super) fn sheet(s: &CalibrationSession) -> Sheet {
    let m = s.get_mosaic();
    let rounder = make_display_rounder(SpreadsheetSession::axes(s));
    let active = s.get_active_dataset_index();
    let (noun, wide, high) = if m.lying { ("Row", "Height", "width") } else { ("Column", "Width", "height") };
    let column = |min, align, pad, rule, title: &str| Column { min, align, pad, rule, title: title.into() };
    let mut columns = vec![
        column(0.0, Align::Max, (0.0, 10.0), false, "#"),
        column(96.0, Align::Min, (0.0, 12.0), false, noun),
        column(0.0, Align::Max, (0.0, 12.0), false, wide),
    ];
    let mut names = vec![Head { ink: Ink::Legend, ..Head::new(0, "#", Align::Max) }, Head::new(1, noun, Align::Min), Head::new(2, wide, Align::Max)];
    let infos = s.get_dataset_infos();
    for d in &infos {
        names.push(Head { ink: if d.index == active { Ink::Primary } else { Ink::Normal }, ..Head::new(columns.len(), d.name.clone(), Align::Max) });
        columns.push(column(if d.index == active { 64.0 } else { 0.0 }, Align::Max, (10.0, 12.0), true, &format!("{} {high}", d.name)));
    }
    let size = |e: (f64, f64), at: [f64; 2], dim: usize| fmt_value(rounder.scalar_at_data(e.1 - e.0, &at, dim));
    let mut rows = Vec::new();
    for (i, strip) in m.strips.iter().enumerate() {
        let of = |series: usize| strip.tiles.iter().filter(move |t| t.series == series);
        // tiles of one series can stand in one column, as where all are drawn in one gray
        let lines = infos.iter().map(|d| of(d.index).count()).max().unwrap_or(1);
        for line in 0..lines {
            let mut row = if line == 0 {
                let e = strip.extent(m.lying);
                let at = strip.tiles.first().map_or([0.0; 2], |t| [t.x.0, t.y.0]);
                vec![
                    Cell::text((i + 1).to_string()).ink(Ink::Legend),
                    Cell::name(NameOf::MosaicStrip(i), strip.name.as_deref().unwrap_or_default(), format!("{noun} {}", i + 1), format!("Double-click to name this {}, as the figure prints it", noun.to_lowercase())),
                    Cell::text(size(e, at, usize::from(m.lying))),
                ]
            } else {
                vec![Cell::text(""), Cell::text(""), Cell::text("")]
            };
            for d in &infos {
                let on = d.index == active;
                row.push(match of(d.index).nth(line) {
                    Some(t) => {
                        let e = if m.lying { t.x } else { t.y };
                        let mut c = Cell::text(size(e, [t.x.0, t.y.0], usize::from(!m.lying))).target(Target::Tuple { series: t.series, tuple: t.tuple });
                        c.tip = Some(format!("From {} to {}", fmt_value(rounder.scalar_at_data(e.0, &[t.x.0, t.y.0], usize::from(!m.lying))), fmt_value(rounder.scalar_at_data(e.1, &[t.x.0, t.y.0], usize::from(!m.lying)))).into());
                        c.remove = on.then_some((t.series, t.tuple));
                        c
                    }
                    None => Cell::text(if line == 0 { "-" } else { "" }).ink(Ink::Legend).target(Target::Series(d.index)),
                });
            }
            rows.push(row);
        }
    }
    Sheet { id: "mosaic", columns, heads: vec![names], rows: rows.len(), boxed: false, empty: rows.is_empty(), body: Body::Cells(rows) }
}
