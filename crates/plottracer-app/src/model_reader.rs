//! The bundled models answering `auto_axes.rs`'s questions: a picture's axes, and a row of printed names.

use crate::auto_axes::{Answer, FigureReader, LabelBand, Wake};
use crate::extraction_readers::OTHER;
use crate::raster::Raster;
use plottracer_engine::spider_read::SpiderRead;
use plottracer_engine::ternary_read::TernaryRead;
use plottracer_engine::label_calibration::AxesFromLabels;
use plottracer_engine::ocr_words_to_ticks::TickReading;
use plottracer_models::reader::Band;
use plottracer_models::{Answer as Read, Models, Question};
use std::sync::Arc;

pub struct ModelReader(pub Models);

impl FigureReader for ModelReader {
    fn axes(&self, img: Arc<Raster>, wake: Wake) -> Answer<AxesFromLabels> {
        let size = (img.width, img.height);
        let mut pending = self.0.put(Question::Axes, img, size, wake);
        Box::new(move || {
            Some(pending.poll()?.and_then(|a| match a {
                Read::Axes(read) => Ok(*read),
                _ => Err(OTHER.into()),
            }))
        })
    }

    fn spider(&self, img: Arc<Raster>, wake: Wake) -> Answer<Option<SpiderRead>> {
        let size = (img.width, img.height);
        let mut pending = self.0.put(Question::Spider, img, size, wake);
        Box::new(move || {
            Some(pending.poll()?.and_then(|a| match a {
                Read::Spider(read) => Ok(read),
                _ => Err(OTHER.into()),
            }))
        })
    }

    fn ternary(&self, img: Arc<Raster>, wake: Wake) -> Answer<Option<TernaryRead>> {
        let size = (img.width, img.height);
        let mut pending = self.0.put(Question::Ternary, img, size, wake);
        Box::new(move || {
            Some(pending.poll()?.and_then(|a| match a {
                Read::Ternary(read) => Ok(read),
                _ => Err(OTHER.into()),
            }))
        })
    }

    fn names(&self, img: Arc<Raster>, band: LabelBand, wake: Wake) -> Answer<(Vec<TickReading>, f64)> {
        let band = Band { rect: band.rect, dividers: band.dividers, along: band.along, axis_at: band.axis_at, angle_radians: band.angle_radians };
        let size = (img.width, img.height);
        let mut pending = self.0.put(Question::Names(band), img, size, wake);
        Box::new(move || {
            Some(pending.poll()?.and_then(|a| match a {
                Read::Names(read) => Ok((read.proposals, read.angle_radians)),
                _ => Err(OTHER.into()),
            }))
        })
    }
}
