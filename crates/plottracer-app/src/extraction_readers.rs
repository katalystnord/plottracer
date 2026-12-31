//! The bundled models answering a run's questions (`extraction::FigureReaders`): the legend and the bars from the
//! detectors, the words of a legend and of a contour's label from the text reader.
//!
//! A run waits for each answer on a thread of its own. In a browser it has none, and waiting would stop the page the
//! answer comes through: there a run notes what it has to know, the models read all of that, and the run goes again
//! with the answers (`extraction::follow_run`).

use crate::app::PlotTracerApp;
use crate::extraction::FigureReaders;
use crate::model_reader::ModelReader;
use crate::raster::Raster;
use plottracer_core::algorithms::find_lines::labels::RawRead;
use plottracer_engine::image_edit::CropRect;
use plottracer_engine::legend_read::OcrWord;
use plottracer_engine::ocr_words_to_ticks::TickReading;
use plottracer_engine::picture_axes::Detection;
use plottracer_engine::seen_markers::SeenMarker;
use plottracer_models::reader::Band;
use plottracer_models::{Answer, Models, Question};
use std::sync::Arc;

pub(crate) const OTHER: &str = "The reader answered another question.";

impl ModelReader {
    #[cfg(not(target_arch = "wasm32"))]
    fn wait(&self, question: Question, img: &Raster) -> Result<Answer, String> {
        self.0.put(question, Arc::new(img.clone()), (img.width, img.height), || {}).wait()
    }

    #[cfg(target_arch = "wasm32")]
    fn wait(&self, question: Question, img: &Raster) -> Result<Answer, String> {
        later::known(question, img)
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
        let Answer::Elements(found) = self.wait(Question::Elements, img)? else { return Err(OTHER.into()) };
        Ok(found)
    }

    fn markers(&self, img: &Raster) -> Result<Vec<SeenMarker>, String> {
        let Answer::Markers(seen) = self.wait(Question::Markers, img)? else { return Err(OTHER.into()) };
        Ok(seen)
    }

    fn scatter(&self, img: &Raster) -> Result<f64, String> {
        let Answer::GraphType(_, _, scatter) = self.wait(Question::GraphType, img)? else { return Err(OTHER.into()) };
        Ok(scatter)
    }

    fn words(&self, img: &Raster, part: &CropRect, whiten_color: bool) -> Result<Vec<OcrWord>, String> {
        let Answer::Words(words) = self.wait(Question::Words { part: *part, whiten: whiten_color }, img)? else { return Err(OTHER.into()) };
        Ok(words)
    }

    fn names(&self, img: &Raster, band: Band) -> Result<Vec<TickReading>, String> {
        let Answer::Names(read) = self.wait(Question::Names(band), img)? else { return Err(OTHER.into()) };
        Ok(read.proposals)
    }

    fn label(&self, crop: &Raster) -> Result<RawRead, String> {
        let Answer::Label(text, confidence) = self.wait(Question::Label, crop)? else { return Err(OTHER.into()) };
        Ok(RawRead { text: Some(text), confidence: Some(confidence) })
    }
}

/// What a run in the browser has to know, and what it has been told.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) mod later {
    use super::*;
    use std::cell::RefCell;

    type Told = Vec<(Question, u64, Result<Answer, String>)>;

    thread_local! {
        static TOLD: RefCell<Told> = RefCell::default();
        static ASKED: RefCell<Vec<(Question, u64, Arc<Raster>)>> = RefCell::default();
    }

    /// Which picture it is, by what is in it: a run cuts its labels out anew each time.
    fn picture(img: &Raster) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (img.width, img.height, &img.rgba).hash(&mut h);
        h.finish()
    }

    pub(crate) fn known(question: Question, img: &Raster) -> Result<Answer, String> {
        let of = picture(img);
        if let Some(a) = TOLD.with_borrow(|t| t.iter().find(|(q, i, _)| *i == of && *q == question).map(|t| t.2.clone())) {
            return a;
        }
        ASKED.with_borrow_mut(|a| {
            if !a.iter().any(|(q, i, _)| *i == of && *q == question) {
                a.push((question, of, Arc::new(img.clone())));
            }
        });
        Err("It is still being read.".into())
    }

    /// A new run knows nothing.
    pub(crate) fn begin() {
        TOLD.take();
        ASKED.take();
    }

    /// What the last go had to know and was not told; empty when that go is good.
    pub(crate) fn asked() -> Vec<(Question, u64, Arc<Raster>)> {
        ASKED.take()
    }

    pub(crate) fn tell(question: Question, of: u64, answer: Result<Answer, String>) {
        TOLD.with_borrow_mut(|t| t.push((question, of, answer)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// In a browser a run goes again until nothing it had to know is missing.
    #[test]
    fn a_question_is_noted_once_and_answered_the_next_time() {
        later::begin();
        let img = Raster { rgba: vec![9; 16], width: 2, height: 2 };
        assert!(later::known(Question::Label, &img).is_err() && later::known(Question::Label, &img.clone()).is_err());
        let asked = later::asked();
        assert_eq!(asked.len(), 1);
        for (q, of, _) in asked {
            later::tell(q, of, Ok(Answer::Label("7".into(), 0.9)));
        }
        assert_eq!(later::known(Question::Label, &img), Ok(Answer::Label("7".into(), 0.9)));
        assert!(later::known(Question::Elements, &img).is_err(), "another question");
        let other = Raster { rgba: vec![8; 16], width: 2, height: 2 };
        assert!(later::known(Question::Label, &other).is_err(), "another picture");
        assert_eq!(later::asked().len(), 2);
    }
}
