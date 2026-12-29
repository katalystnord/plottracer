//! Check against the figure: the record laid back over the picture, and what disagrees listed in Places to check. Cases:
//! `docs/v3.7-check-cases.md`.

use crate::places::{append_places, LinePlace, ListedBy, PlaceSort};
use crate::raster::Raster;
use crate::workspace::Workspace;
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_core::algorithms::line_style::paper_colour;
use plottracer_engine::second_look::{second_look, Disagreement, Figure, Odd, Recorded};
use plottracer_engine::seen_markers::SeenMarker;

/// The most places listed for one series and one reason; the rest are counted in the last.
const LISTED: usize = 5;

impl Workspace {
    /// The graph types whose record can be laid back over the figure: points and lines.
    pub fn can_check(&self) -> bool {
        matches!(self.session.get_config().id, "xy" | "categorical")
    }

    /// The series that were compared, by index, and where the figure disagrees with them.
    pub fn disagreements(&self, img: &Raster, markers: Option<&[SeenMarker]>) -> (Vec<usize>, plottracer_engine::second_look::SecondLook) {
        let of: Vec<usize> = (0..self.session.series_count()).filter(|&i| {
            let d = &self.session.all_series()[i];
            d.get_count() > 0 && plottracer_engine::error_relation::get_error_relation(d).is_none()
        }).collect();
        let series: Vec<Recorded> = of.iter().map(|&i| {
            let caps = self.session.get_cap_pixel_roles(i as i64);
            Recorded {
                points: self.session.all_series()[i].all_points().iter().enumerate().filter(|(k, _)| caps.get(*k).is_none_or(Option::is_none)).map(|(_, p)| [p.x, p.y]).collect(),
                followed: self.session.found_line_id(i as i64).is_some(),
            }
        }).collect();
        let region = self.search_region().map_or(IBox { x0: 0.0, y0: 0.0, x1: img.width as f64, y1: img.height as f64 }, |r| IBox { x0: r.x, y0: r.y, x1: r.x + r.width, y1: r.y + r.height });
        let not_data: Vec<IBox> = self.session.get_not_data_regions().iter().map(|r| IBox { x0: r.x, y0: r.y, x1: r.x + r.width, y1: r.y + r.height }).collect();
        let figure = Figure { rgba: &img.rgba, width: img.width, height: img.height, paper: paper_colour(&img.rgba, img.width, img.height), region, not_data: &not_data, markers };
        let look = second_look(&figure, &series);
        (of, look)
    }

    /// Why the check is grayed, or None when it can be pressed.
    pub fn check_greyed(&self) -> Option<&'static str> {
        (!self.session.is_calibrated() || self.session.all_series().iter().all(|d| d.get_count() == 0)).then_some("Record some points first: they are compared with the figure.")
    }

    /// The button's own run.
    pub(crate) fn check_figure(&mut self) {
        let Some(img) = self.reading_image() else { return };
        let seen = self.extraction.inputs.readers.clone().and_then(|r| r.markers(&img).ok());
        self.extraction.said.check = Some(self.check_against(&img, seen.as_deref()));
    }

    /// Lists where the figure and the record disagree, and says how many places there are.
    pub(crate) fn check_against(&mut self, img: &Raster, markers: Option<&[SeenMarker]>) -> String {
        let (of, look) = self.disagreements(img, markers);
        self.extraction.places.retain(|p| p.from != Some(ListedBy::Check));
        let mut places = Vec::new();
        let name = |i: usize| self.session.all_series()[of[i]].name.clone();
        for i in 0..of.len() {
            for odd in [Odd::NotRecorded, Odd::NoPoint, Odd::NoMarker, Odd::NotDrawn] {
                let all: Vec<&Disagreement> = look.odd.iter().filter(|d| d.series == i && d.odd == odd).collect();
                for (k, d) in all.iter().take(LISTED).enumerate() {
                    let more = if k + 1 == LISTED && all.len() > LISTED { format!(" So it is at {} more places.", all.len() - LISTED) } else { String::new() };
                    places.push(LinePlace::new(PlaceSort::Check, d.at, format!("{}{more}", said_of(&name(i), d))).from(ListedBy::Check));
                }
            }
        }
        let unknown: Vec<String> = look.unknown.iter().map(|&i| name(i)).collect();
        let n = look.odd.len();
        append_places(&mut self.extraction.places, places);
        let mut said = match n {
            0 if unknown.len() == of.len() => String::new(),
            0 => "Checked against the figure: every point is on something drawn, and nothing drawn like it was left out.".into(),
            1 => "Checked against the figure: they disagree at 1 place, listed under Places to check.".into(),
            n => format!("Checked against the figure: they disagree at {n} places, listed under Places to check."),
        };
        if !unknown.is_empty() {
            let what = format!("{} could not be checked: the points are not on anything drawn in one color.", unknown.join(", "));
            said = if said.is_empty() { what } else { format!("{said} {what}") };
        }
        said
    }
}

fn said_of(name: &str, d: &Disagreement) -> String {
    match (d.odd, d.count) {
        (Odd::NotRecorded, _) => format!("{name}: the line is drawn here too, and no points are on it."),
        (Odd::NoPoint, _) => format!("{name}: a marker stands here without a point."),
        (Odd::NoMarker, 1) => format!("{name}: this point is on no marker."),
        (Odd::NoMarker, n) => format!("{name}: {n} of its points are on no marker, this one first."),
        (Odd::NotDrawn, 1) => format!("{name}: a point, but nothing is drawn here."),
        (Odd::NotDrawn, n) => format!("{name}: {n} points, but nothing is drawn here."),
    }
}
