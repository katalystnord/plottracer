//! What may be asked of the models, as something that can be sent: in a browser the models live in a worker of their
//! own, and a question goes there and its answer comes back as text.

use crate::picture::Picture;
use crate::reader::{About, Band, BandReading, Reader};
use crate::runtime::Stop;
use plottracer_engine::image_edit::CropRect;
use plottracer_engine::label_calibration::AxesFromLabels;
use plottracer_engine::legend_read::OcrWord;
use plottracer_engine::picture_axes::Detection;
use plottracer_engine::seen_markers::SeenMarker;
use plottracer_engine::spider_read::SpiderRead;
use plottracer_engine::ternary_read::TernaryRead;
use serde::{Deserialize, Serialize};

const NO_PIXELS: &str = "The figure has no pixels to read.";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Question {
    GraphType,
    Axes,
    /// The center and the axes of a spider chart.
    Spider,
    /// The triangle of a ternary diagram and what its corners stand for.
    Ternary,
    Names(Band),
    Elements,
    /// The markers on the figure, the legend's among them.
    Markers,
    Words { part: CropRect, whiten: bool },
    Label,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Answer {
    /// The type to suggest, and how likely a spider is.
    GraphType(Option<String>, f64),
    Axes(Box<AxesFromLabels>),
    Spider(Option<SpiderRead>),
    Ternary(Option<TernaryRead>),
    Names(BandReading),
    Elements(Vec<Detection>),
    Markers(Vec<SeenMarker>),
    Words(Vec<OcrWord>),
    /// The text, and how sure of it the reader is, 0 to 1.
    Label(String, f64),
}

impl Question {
    pub fn about(&self) -> About {
        match self {
            Question::GraphType => About::GraphType,
            Question::Axes | Question::Spider | Question::Ternary | Question::Elements | Question::Markers => About::Axes,
            Question::Names(_) | Question::Words { .. } | Question::Label => About::Text,
        }
    }

    /// The model files it needs, under the folder of all of them.
    pub fn files(&self) -> Vec<&'static str> {
        const TEXT: [&str; 3] = ["ocr-model/det.onnx", "ocr-model/rec.onnx", "ocr-model/rec-chars.json"];
        const DETECTOR: &str = "figdet-model/detector.onnx";
        match self {
            Question::GraphType => vec!["figtype-model/own.onnx", "figtype-model/docling.onnx"],
            Question::Elements => vec![DETECTOR],
            Question::Markers => vec!["marker-model/markers.onnx"],
            Question::Axes => [&TEXT[..], &[DETECTOR]].concat(),
            Question::Spider | Question::Ternary | Question::Names(_) | Question::Words { .. } | Question::Label => TEXT.to_vec(),
        }
    }

    pub fn put(&self, reader: &mut Reader, rgba: &[u8], width: usize, height: usize, stop: &Stop) -> Result<Answer, String> {
        let img = &Picture::new(rgba, width, height).ok_or(NO_PIXELS)?;
        Ok(match self {
            Question::GraphType => {
                let s = reader.suggest_type(img, stop)?;
                Answer::GraphType(s.type_id.map(str::to_string), s.spider)
            }
            Question::Axes => Answer::Axes(Box::new(reader.read_picture_axes(img, stop)?)),
            Question::Spider => Answer::Spider(reader.read_spider_axes(img, stop)?),
            Question::Ternary => Answer::Ternary(reader.read_ternary_axes(img, stop)?),
            Question::Names(band) => Answer::Names(reader.read_band(img, band, stop)?),
            Question::Elements => Answer::Elements(reader.detect_elements(img, stop)?),
            Question::Markers => Answer::Markers(reader.see_markers(img, stop)?),
            Question::Words { part, whiten } => Answer::Words(reader.read_region_words(img, part, *whiten, stop)?),
            Question::Label => {
                let (text, confidence) = reader.read_label_crop(img, stop)?;
                Answer::Label(text, confidence)
            }
        })
    }
}
