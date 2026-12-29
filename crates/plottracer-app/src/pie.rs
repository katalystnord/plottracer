//! A pie read by itself: its outline for the calibration, and every slice with its name. Cases:
//! docs/v3.8-pie-cases.md.

use crate::places::{append_places, LinePlace, PlaceSort};
use crate::raster::Raster;
use crate::workspace::Workspace;
use plottracer_core::algorithms::line_style::paper_colour;
use plottracer_core::algorithms::pie_read::{read_pies, PieMiss, PieRead, PieSlice};
use plottracer_core::algorithms::sample_pixel::PixelSource;
use plottracer_core::model::axes::pie::meeting_text;
use plottracer_core::model::plot_data_axes::AnyAxes;
use plottracer_engine::image_edit::CropRect;
use plottracer_engine::pie_names::{names_by_color, slice_texts};
use std::f64::consts::TAU;

/// A slice this many points of a hundred off the percentage printed on it is worth a look: printed ones are rounded.
const OFF: f64 = 1.5;

fn refusal(why: PieMiss) -> String {
    match why {
        PieMiss::NoCircle | PieMiss::Several(_) => "No pie was found. Click points on its outline, then each edge between two slices.".into(),
        PieMiss::NoSlices => "The outline of a pie was found, but no slices in it. Click points on its outline, then each edge between two slices.".into(),
        PieMiss::PulledApart => "Slices beside each other are pulled out of the pie, so where one ends and the next begins is not drawn. Read them by hand with Exploded slice.".into(),
    }
}

/// A turn as it is typed. Half a pie and a whole one are drawn as such, and measured to a fraction of a degree.
fn degrees(sweep: f64) -> String {
    let d = sweep.to_degrees();
    let whole = [90.0, 180.0, 270.0, 360.0].into_iter().find(|w| (d - w).abs() < 1.5);
    format!("{}", whole.unwrap_or((d * 10.0).round() / 10.0))
}

/// Points on the outline of a tilted pie: five fix an ellipse, and the wall below hides none of these.
const ON_AN_ELLIPSE: usize = 8;

impl Workspace {
    pub(crate) fn is_pie(&self) -> bool {
        self.config_id == "pie"
    }

    /// Every pie on the figure, or in the data area where one is marked, by rows from the top left.
    pub(crate) fn pies_on(&self, img: &Raster) -> Result<Vec<PieRead>, String> {
        let mut pies = read_pies(&PixelSource { data: &img.rgba, width: img.width, height: img.height }, paper_colour(&img.rgba, img.width, img.height)).map_err(refusal)?;
        if let Some(a) = self.session.get_data_area() {
            pies.retain(|p| p.x > a.x && p.y > a.y && p.x < a.x + a.width && p.y < a.y + a.height);
        }
        if pies.is_empty() { Err("No pie was found in the data area.".into()) } else { Ok(pies) }
    }

    /// The first pie no other graph of the figure is of.
    fn pie_to_read(&self, img: &Raster) -> Result<PieRead, String> {
        let pies = self.pies_on(img)?;
        let taken: Vec<(f64, f64)> = self.graphs.waiting().filter_map(|g| match g.session(img.height).get_axes() {
            Some(AnyAxes::Pie(p)) => Some(p.get_centre()),
            _ => None,
        }).collect();
        let free = |p: &&PieRead| taken.iter().all(|t| (t.0 - p.x).hypot(t.1 - p.y) > 0.5 * p.b);
        pies.iter().find(free).cloned().ok_or_else(|| "Every pie found on this figure has a graph already.".to_string())
    }

    /// The outline found and its points placed, for Calibrate to be pressed: one press is one undo step.
    pub(crate) fn place_outline(&mut self, img: &Raster) {
        let pie = match self.pie_to_read(img) {
            Ok(p) => p,
            Err(why) => {
                self.calib.refusal = Some(why);
                return;
            }
        };
        self.calib.refusal = None;
        self.session.set_option("isTilted", if pie.is_tilted() { "true" } else { "false" });
        self.session.set_global_field_value("sweep", &degrees(pie.sweep));
        self.session.set_global_field_value("meets", &meeting_text(if pie.is_tilted() { pie.meets() } else { (0.0, 0.0) }));
        while pie.is_tilted() && self.session.get_repeat_count() < ON_AN_ELLIPSE && self.session.add_repeat() {}
        let keys: Vec<String> = self.session.get_steps().into_iter().map(|s| s.key).collect();
        let whole = pie.sweep > TAU - 1e-6;
        for (i, key) in keys.iter().enumerate() {
            // on what is drawn of it
            let turn = if whole { TAU * (i as f64 / keys.len() as f64 - 0.25) } else { pie.slices[0].from + pie.sweep * i as f64 / (keys.len() - 1).max(1) as f64 };
            if self.session.choose_step(key) {
                self.session.handle_calibration_click(pie.x + pie.r * turn.cos(), pie.y + pie.b * turn.sin());
            }
        }
    }

    /// Every slice in one press: its two edges, and its name from the legend or from beside it.
    pub(crate) fn auto_extract_slices(&mut self) -> bool {
        self.extraction.said.auto = None;
        match self.slices_read() {
            Ok(said) => {
                self.extraction.said.auto = Some(said);
                true
            }
            Err(why) => {
                self.extraction.said.refusal = Some(why);
                false
            }
        }
    }

    fn slices_read(&mut self) -> Result<Vec<String>, String> {
        let Some(AnyAxes::Pie(axes)) = self.session.get_axes() else { return Err("Calibrate the pie first, by its outline.".into()) };
        let (center, radius) = (axes.get_centre(), axes.get_radius());
        let img = self.image.clone().ok_or("Open an image first.")?;
        let pies = self.pies_on(&img)?;
        let far = |p: &PieRead| (p.x - center.0).hypot(p.y - center.1);
        let which = (0..pies.len()).min_by(|&a, &b| far(&pies[a]).total_cmp(&far(&pies[b]))).unwrap_or(0);
        let pie = pies[which].clone();
        if far(&pie) > 0.5 * radius {
            return Err("No slices were found in the pie that is calibrated. Click each edge between two slices.".into());
        }
        self.session.clear_points();
        // as by hand: a click where the first begins, then one where each ends
        for (x, y) in std::iter::once(pie.slices[0].rim[0]).chain(pie.slices.iter().map(|s| s.rim[1])) {
            self.session.add_data_point(x, y).map_err(|e| e.to_string())?;
        }
        self.session.end_chain();
        let n = pie.slices.len();
        let mut said = vec![format!("{n} slices")];
        if pies.len() > 1 {
            said.push(format!("This is pie {} of {} on the figure: + Add a graph gives each of the others one of its own", which + 1, pies.len()));
        }
        let out = pie.slices.iter().filter(|s| s.pulled_out > 0.0).count();
        if out > 0 {
            said.push(match out {
                1 => "One is pulled out, measured between the edges of its neighbors".into(),
                _ if out == n => "All stand apart, each measured from halfway between it and the next".to_string(),
                _ => format!("{out} are pulled out, each measured between the edges of its neighbors"),
            });
        }
        said.push(self.name_slices(&img, &pie));
        Ok(said)
    }

    /// Names the slices and compares them with the percentages printed; what to say of the names.
    fn name_slices(&mut self, img: &Raster, pie: &PieRead) -> String {
        let n = pie.slices.len();
        let Some(readers) = self.extraction.inputs.readers.clone() else { return "Names: the text reader is not here; type them in the table".into() };
        let legend = self.session.get_legend_region();
        let by_color = legend.and_then(|l| self.legend_entries(img, l).ok()).map(|entries| {
            let known: Vec<(String, Option<[f64; 3]>)> = entries.into_iter().filter(|e| !e.name.is_empty()).map(|e| (e.name, e.colour)).collect();
            names_by_color(pie, &known)
        });
        let whole = CropRect { x: 0.0, y: 0.0, width: img.width as f64, height: img.height as f64 };
        let mut words = readers.words(img, &whole, false).unwrap_or_default();
        if let Some(l) = legend {
            words.retain(|w| {
                let (x, y) = ((w.bbox.x0 + w.bbox.x1) / 2.0, (w.bbox.y0 + w.bbox.y1) / 2.0);
                x < l.x || y < l.y || x > l.x + l.width || y > l.y + l.height
            });
        }
        let texts = slice_texts(pie, &words);
        let mut names: Vec<Option<String>> = texts.iter().map(|t| t.name.clone()).collect();
        // a title or a note stands beside one slice; names stand beside most
        if names.iter().flatten().count() * 2 < n {
            names = vec![None; n];
        }
        // a legend that names most of them is what names them all
        if let Some(own) = by_color.filter(|o| o.iter().flatten().count() * 2 > n) {
            names = own;
        }
        for (i, name) in names.iter().enumerate() {
            if let Some(name) = name {
                self.session.set_tuple_label(i as i64, name);
            }
        }
        let whole_pie: f64 = self.session.get_tuple_rows(None).iter().filter_map(|r| r.derived).sum();
        let mut places = Vec::new();
        let on = |s: &PieSlice| {
            let (x, y) = pie.at((s.from + s.to) / 2.0, 0.7);
            [x, y]
        };
        for (row, (slice, text)) in self.session.get_tuple_rows(None).iter().zip(pie.slices.iter().zip(&texts)) {
            let (Some(read), Some(printed)) = (row.derived, text.percent) else { continue };
            let read = 100.0 * read / whole_pie;
            if text.percents > 1 {
                places.push(LinePlace::new(PlaceSort::Check, on(slice), format!("{} percentages are printed on this slice: it may be more than one.", text.percents)));
            } else if (read - printed).abs() > OFF {
                let who = if row.label.is_empty() { "This slice".to_string() } else { row.label.clone() };
                places.push(LinePlace::new(PlaceSort::Check, on(slice), format!("{who} is drawn as {read:.1}% of the pie, and {printed}% is printed on it.")));
            }
        }
        let named = names.iter().flatten().count();
        for (slice, _) in pie.slices.iter().zip(&names).filter(|(_, name)| name.is_none() && named > 0) {
            places.push(LinePlace::new(PlaceSort::Label, on(slice), "No name was read for this slice."));
        }
        append_places(&mut self.extraction.places, places);
        match names.iter().flatten().count() {
            0 => "Names: none were found; type them in the table".into(),
            k => format!("Names: {k} of {n} read - check them in the table"),
        }
    }
}
