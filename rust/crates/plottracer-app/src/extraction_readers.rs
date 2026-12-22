//! The bundled models answering a run's questions (`extraction::FigureReaders`): the legend and the bars from the
//! detectors, the words of a legend and of a contour's label from the text reader.

use crate::app::PlotTracerApp;
use crate::extraction::FigureReaders;
use crate::model_reader::ModelReader;
use crate::raster::Raster;
use plottracer_core::algorithms::detected_bars::DetectedBarProposal;
use plottracer_core::algorithms::find_lines::labels::RawRead;
use plottracer_engine::image_edit::CropRect;
use plottracer_engine::legend_read::OcrWord;
use plottracer_engine::picture_axes::Detection;
use plottracer_models::reader::{About, Reader};
use plottracer_models::runtime::Stop;
use plottracer_models::{Models, Picture};
use std::sync::Arc;

const NO_PIXELS: &str = "The figure has no pixels to read.";

impl ModelReader {
    /// A run has its own thread, and waits there for the models' one.
    fn wait<T: Send + 'static>(&self, about: About, img: &Raster, job: impl FnOnce(&mut Reader, &Picture, &Stop) -> Result<T, String> + Send + 'static) -> Result<T, String> {
        let img = img.clone();
        self.0.ask(about, move |reader, stop| job(reader, &Picture::new(&img.rgba, img.width, img.height).ok_or(NO_PIXELS)?, stop), || {}).wait()
    }
}

impl PlotTracerApp {
    /// The bundled models, for the axes, the printed names, the legend, the bars and the labels.
    pub fn use_models(&mut self, models: Models) {
        self.suggesting.models = Some(models.clone());
        self.auto_axes.reader = Some(Box::new(ModelReader(models.clone())));
        self.w.extraction.inputs.readers = Some(Arc::new(ModelReader(models)));
    }
}

impl FigureReaders for ModelReader {
    fn elements(&self, img: &Raster) -> Result<Vec<Detection>, String> {
        self.wait(About::Axes, img, |r, p, stop| r.detect_elements(p, stop))
    }

    fn bars(&self, img: &Raster) -> Result<Vec<DetectedBarProposal>, String> {
        let seen = self.wait(About::Axes, img, |r, p, stop| r.detect_bars(p, stop))?;
        Ok(seen.iter().map(|b| DetectedBarProposal { x0: b.r#box.x0, y0: b.r#box.y0, x1: b.r#box.x1, y1: b.r#box.y1, score: b.score }).collect())
    }

    fn words(&self, img: &Raster, part: &CropRect, whiten_color: bool) -> Result<Vec<OcrWord>, String> {
        let part = *part;
        self.wait(About::Text, img, move |r, p, stop| r.read_region_words(p, &part, whiten_color, stop))
    }

    fn label(&self, crop: &Raster) -> Result<RawRead, String> {
        let (text, confidence) = self.wait(About::Text, crop, |r, p, stop| r.read_label_crop(p, stop))?;
        Ok(RawRead { text: Some(text), confidence: Some(confidence) })
    }
}
