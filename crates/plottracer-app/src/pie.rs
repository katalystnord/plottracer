//! A pie read by itself: its outline for the calibration, and every slice with its name. Cases:
//! docs/v3.8-autotrace-cases.md.

use crate::places::{append_places, LinePlace, PlaceSort};
use crate::raster::Raster;
use crate::workspace::Workspace;
use plottracer_core::algorithms::line_style::paper_colour;
use plottracer_core::algorithms::pie_read::{read_pie, PieMiss, PieRead};
use plottracer_core::algorithms::sample_pixel::PixelSource;
use plottracer_engine::axes_type_configs::option_bool;
use plottracer_engine::image_edit::CropRect;
use plottracer_engine::pie_names::{names_by_color, slice_texts};

/// A slice this many points of a hundred off the percentage printed on it is worth a look: printed ones are rounded.
const OFF: f64 = 1.5;

fn refusal(why: PieMiss) -> String {
    match why {
        PieMiss::NoCircle => "No round pie was found. A tilted pie, part of one, or one whose slices all stand apart is read by hand: click points on its outline, then each edge between two slices.".into(),
        PieMiss::Several(n) => format!("There are {n} pies on this figure. Capture them one at a time."),
        PieMiss::NoSlices => "A circle was found, but no slices in it. Click each edge between two slices.".into(),
        PieMiss::PulledApart => "Slices beside each other are pulled out of the pie, so where one ends and the next begins is not drawn. Read them by hand with Exploded slice.".into(),
    }
}

impl Workspace {
    pub(crate) fn is_pie(&self) -> bool {
        self.config_id == "pie"
    }

    fn pie_on(&self, img: &Raster) -> Result<PieRead, String> {
        if option_bool(&self.session.get_options(), "isTilted") {
            return Err("A tilted pie is read by hand: click five or more points on the outline of its top, then each edge between two slices.".into());
        }
        read_pie(&PixelSource { data: &img.rgba, width: img.width, height: img.height }, paper_colour(&img.rgba, img.width, img.height)).map_err(refusal)
    }

    /// The outline found and its points placed, for Calibrate to be pressed: one press is one undo step.
    pub(crate) fn place_outline(&mut self, img: &Raster) {
        let pie = match self.pie_on(img) {
            Ok(p) => p,
            Err(why) => {
                self.calib.refusal = Some(why);
                return;
            }
        };
        self.calib.refusal = None;
        let keys: Vec<String> = self.session.get_steps().into_iter().map(|s| s.key).collect();
        for (i, key) in keys.iter().enumerate() {
            let turn = std::f64::consts::TAU * (i as f64 / keys.len() as f64 - 0.25);
            if self.session.choose_step(key) {
                self.session.handle_calibration_click(pie.x + pie.r * turn.cos(), pie.y + pie.r * turn.sin());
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
        if self.session.get_axes().is_none() {
            return Err("Calibrate the pie first, by its outline.".into());
        }
        let img = self.image.clone().ok_or("Open an image first.")?;
        let pie = self.pie_on(&img)?;
        self.session.clear_points();
        let rim = |turn: f64| (pie.x + pie.r * turn.cos(), pie.y + pie.r * turn.sin());
        // as by hand: a click where the first begins, then one where each ends
        for turn in std::iter::once(pie.slices[0].from).chain(pie.slices.iter().map(|s| s.to)) {
            let (x, y) = rim(turn);
            self.session.add_data_point(x, y).map_err(|e| e.to_string())?;
        }
        self.session.end_chain();
        let n = pie.slices.len();
        let mut said = vec![format!("{n} slices")];
        let out = pie.slices.iter().filter(|s| s.pulled_out).count();
        if out > 0 {
            said.push(format!("{} pulled out, measured between the edges of its neighbors", if out == 1 { "One is".into() } else { format!("{out} are") }));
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
        for (row, (slice, text)) in self.session.get_tuple_rows(None).iter().zip(pie.slices.iter().zip(&texts)) {
            let (Some(read), Some(printed)) = (row.derived, text.percent) else { continue };
            let read = 100.0 * read / whole_pie;
            if text.percents > 1 {
                let middle = (slice.from + slice.to) / 2.0;
                places.push(LinePlace::new(PlaceSort::Check, [pie.x + 0.7 * pie.r * middle.cos(), pie.y + 0.7 * pie.r * middle.sin()], format!("{} percentages are printed on this slice: it may be more than one.", text.percents)));
            } else if (read - printed).abs() > OFF {
                let middle = (slice.from + slice.to) / 2.0;
                let who = if row.label.is_empty() { "This slice".to_string() } else { row.label.clone() };
                places.push(LinePlace::new(PlaceSort::Check, [pie.x + 0.7 * pie.r * middle.cos(), pie.y + 0.7 * pie.r * middle.sin()], format!("{who} is drawn as {read:.1}% of the pie, and {printed}% is printed on it.")));
            }
        }
        let named = names.iter().flatten().count();
        for (slice, _) in pie.slices.iter().zip(&names).filter(|(_, name)| name.is_none() && named > 0) {
            let middle = (slice.from + slice.to) / 2.0;
            places.push(LinePlace::new(PlaceSort::Label, [pie.x + 0.7 * pie.r * middle.cos(), pie.y + 0.7 * pie.r * middle.sin()], "No name was read for this slice."));
        }
        append_places(&mut self.extraction.places, places);
        match names.iter().flatten().count() {
            0 => "Names: none were found; type them in the table".into(),
            k => format!("Names: {k} of {n} read - check them in the table"),
        }
    }
}
