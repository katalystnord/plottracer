//! The bundled models answering `auto_axes.rs`'s questions: a picture's axes, and a row of printed names.

use crate::auto_axes::{Answer, FigureReader, LabelBand, Wake};
use crate::raster::Raster;
use plottracer_engine::label_calibration::AxesFromLabels;
use plottracer_engine::ocr_words_to_ticks::TickReading;
use plottracer_models::reader::{About, Band};
use plottracer_models::{Models, Picture};
use std::sync::Arc;

pub struct ModelReader(pub Models);

const NO_PIXELS: &str = "The figure has no pixels to read.";

impl FigureReader for ModelReader {
    fn axes(&self, img: Arc<Raster>, wake: Wake) -> Answer<AxesFromLabels> {
        let mut pending = self.0.ask(
            About::Axes,
            move |reader, stop| reader.read_picture_axes(&Picture::new(&img.rgba, img.width, img.height).ok_or(NO_PIXELS)?, stop),
            wake,
        );
        Box::new(move || pending.poll())
    }

    fn names(&self, img: Arc<Raster>, band: LabelBand, wake: Wake) -> Answer<(Vec<TickReading>, f64)> {
        let band = Band { rect: band.rect, dividers: band.dividers, along: band.along, axis_at: band.axis_at, angle_radians: band.angle_radians };
        let mut pending = self.0.ask(
            About::Text,
            move |reader, stop| {
                let read = reader.read_band(&Picture::new(&img.rgba, img.width, img.height).ok_or(NO_PIXELS)?, &band, stop)?;
                Ok((read.proposals, read.angle_radians))
            },
            wake,
        );
        Box::new(move || pending.poll())
    }
}
