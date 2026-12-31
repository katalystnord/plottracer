//! What the app asks of the models (`ui/src/ocrClient.ts` over `ui/electron-ocr-worker.cjs`), on the thread that owns
//! them. Each model is loaded on first use and kept; one that failed to load is tried again at the next request.

use crate::paddle::{read_pixels, Reading};
use crate::picture::Picture;
use crate::runtime::{Gpu, Model, Place, Stop, CANCELLED, OUT_OF_TIME};
use crate::{figdet, figtype, markers};
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_core::algorithms::sample_pixel::PixelSource;
use plottracer_engine::spider_read::{number_places, read_spider, rescale, SpiderRead};
use plottracer_engine::bar_numbers::{scale_of_bars, NumberAt};
use plottracer_engine::figure_type::{suggest_graph_type, GraphTypeSuggestion, OwnModel, OWN};
use plottracer_engine::heatmap_axes::{key_crops, key_from_labels, with_key_labels};
use plottracer_engine::image_edit::{crop_image, CropRect};
use plottracer_engine::label_calibration::AxesFromLabels;
use plottracer_engine::legend_read::whiten_colour;
use plottracer_engine::ocr_deskew::{deskew_band, find_band_angle};
use plottracer_engine::ocr_region::{crop_for_ocr, upscale_by, upscale_for_ocr, OcrCrop, OCR_MIN_HEIGHT};
use plottracer_engine::ocr_words_to_ticks::{words_to_ticks, Along, OcrWord, TickReading, WordBox};
use plottracer_engine::panels::{panels, piece_view, pieces};
use plottracer_engine::printed_power::{power_crops, power_text};
use plottracer_engine::picture_axes::{label_bands, label_crops, picture_axes, BandWord, CropRead, Detection, LabelCrop, DETECTION_AT};
use plottracer_engine::seen_markers::SeenMarker;
use std::hash::Hasher;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

/// Where the model files are.
#[derive(Clone, Debug)]
pub struct ModelDirs {
    pub ocr: PathBuf,
    pub figdet: PathBuf,
    pub figtype: PathBuf,
    pub markers: PathBuf,
}

impl ModelDirs {
    /// The folders under one: `ocr-model`, `figdet-model`, `figtype-model`, `marker-model`.
    pub fn under(dir: &Path) -> ModelDirs {
        ModelDirs { ocr: dir.join("ocr-model"), figdet: dir.join("figdet-model"), figtype: dir.join("figtype-model"), markers: dir.join("marker-model") }
    }

    /// `PLOTTRACER_MODELS`, else `models` beside the program (installed; in a Mac's app, in its Resources), else the
    /// source tree's `models`.
    pub fn find() -> ModelDirs {
        if let Some(d) = std::env::var_os("PLOTTRACER_MODELS") {
            return ModelDirs::under(Path::new(&d));
        }
        let program = std::env::current_exe().ok();
        let beside = program.as_deref().and_then(Path::parent).and_then(|d| ["models", "../Resources/models"].iter().map(|m| d.join(m)).find(|d| d.is_dir()));
        ModelDirs::under(&beside.unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models")))
    }
}

struct TextModels {
    det: Model,
    rec: Model,
    chars: Vec<String>,
}

/// What the detector saw on the last picture. The axes, the legend and the bars are each looked for on the same one,
/// and looking takes it half a second or more.
#[derive(Clone, Default)]
pub struct LastSeen(Arc<Mutex<Seen>>);

/// The picture, by its pixels, and what is on it.
type Seen = Option<(u64, Vec<Detection>)>;

impl LastSeen {
    fn key(img: &Picture) -> u64 {
        let mut h = std::hash::DefaultHasher::new();
        h.write_usize(img.width);
        h.write(img.data);
        h.finish()
    }

    fn held(&self) -> MutexGuard<'_, Seen> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn on(&self, img: &Picture) -> Option<Vec<Detection>> {
        let key = Self::key(img);
        self.held().as_ref().filter(|(k, _)| *k == key).map(|(_, d)| d.clone())
    }

    fn keep(&self, img: &Picture, found: &[Detection]) {
        *self.held() = Some((Self::key(img), found.to_vec()));
    }
}

pub struct Reader {
    dirs: ModelDirs,
    gpu: Gpu,
    text: Option<TextModels>,
    figdet: Option<Model>,
    figtype: Option<(Model, Model)>,
    markers: Option<Model>,
    seen: LastSeen,
}

/// What a request was about, for the sentence that says it was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum About {
    Text,
    Axes,
    GraphType,
}

impl About {
    /// The sentence for what went wrong; a cancelled request keeps the word itself, which is never shown.
    pub fn sentence(self, why: &str, stop: &Stop) -> String {
        if why == CANCELLED {
            return CANCELLED.into();
        }
        if why == OUT_OF_TIME {
            return self.late(stop.limit().as_secs_f64());
        }
        let what = match self {
            About::Text => "Could not read the text",
            About::Axes => "Could not find the chart's axes",
            About::GraphType => "Could not read the graph type",
        };
        format!("{what}: {why}")
    }

    pub fn late(self, seconds: f64) -> String {
        let s = seconds.round();
        match self {
            About::Text => format!("The text reader did not answer within {s} seconds, so it was stopped. Try again, and if it keeps happening the OCR engine did not start."),
            About::Axes => format!("The axis reader did not answer within {s} seconds, so it was stopped. Try again, or calibrate by hand."),
            About::GraphType => format!("The graph type reader did not answer within {s} seconds, so it was stopped. Try again, or choose the graph type yourself."),
        }
    }
}

/// A bar the detector saw, whatever its fill.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SeenBar {
    pub r#box: IBox,
    pub score: f64,
}

/// One row of a category axis read: a proposal per tick, and the angle the axis was read at.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BandReading {
    pub proposals: Vec<TickReading>,
    pub angle_radians: f64,
}

/// A label row to be read (`readBandAtAngle`).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Band {
    pub rect: CropRect,
    pub dividers: Vec<(f64, f64)>,
    pub along: Along,
    pub axis_at: f64,
    /// None measures it; a number is the user's own setting, which always wins.
    pub angle_radians: Option<f64>,
}

const EMPTY_BAND: &str = "Nothing could be read in that box. Drag it round the row of labels beneath the axis you marked, clear of the tick marks.";
const EMPTY_AT_ANY_ANGLE: &str =
    "Nothing could be read in that box at any angle. Drag it round the row of labels beneath the axis you marked, clear of the tick marks.";

fn rect_of(b: &IBox) -> CropRect {
    CropRect { x: b.x0, y: b.y0, width: b.x1 - b.x0, height: b.y1 - b.y0 }
}

/// A word read with at least this confidence says that the names were read at that angle.
const SURE_WORD: f64 = 80.0;

/// How many different characters a word has. At a wrong angle a row of names is a comb of strokes, read as "1111111":
/// long, sure, and one character.
fn unlike_characters(text: &str) -> f64 {
    text.chars().filter(|c| !c.is_whitespace()).collect::<std::collections::BTreeSet<char>>().len() as f64
}

impl Reader {
    pub fn new(dirs: ModelDirs, gpu: Gpu) -> Reader {
        Reader::sharing(dirs, gpu, LastSeen::default())
    }

    /// One whose detections can be looked up without waiting for it.
    pub fn sharing(dirs: ModelDirs, gpu: Gpu, seen: LastSeen) -> Reader {
        Reader { dirs, gpu, text: None, figdet: None, figtype: None, markers: None, seen }
    }

    /// Read pixels already cut and turned.
    pub fn read_text(&mut self, crop: &Picture, detector_boxes: bool, stop: &Stop) -> Result<Reading, String> {
        self.read_text_raw(crop, detector_boxes, stop).map_err(|e| About::Text.sentence(&e, stop))
    }

    fn read_text_raw(&mut self, crop: &Picture, detector_boxes: bool, stop: &Stop) -> Result<Reading, String> {
        if self.text.is_none() {
            let load = |name: &str| Model::load(&self.dirs.ocr.join(name), Place::Cpu, &self.gpu, stop);
            self.text = Some(TextModels { det: load("det.onnx")?, rec: load("rec.onnx")?, chars: characters(&self.dirs.ocr.join("rec-chars.json"))? });
        }
        let t = self.text.as_mut().ok_or("the text reader did not start")?;
        read_pixels(&mut t.det, &mut t.rec, &t.chars, crop, detector_boxes, stop)
    }

    fn read_crop(&mut self, crop: &OcrCrop, detector_boxes: bool, stop: &Stop) -> Result<Reading, String> {
        let p = Picture::new(&crop.data, crop.width, crop.height).ok_or("Could not prepare that region to be read.")?;
        self.read_text(&p, detector_boxes, stop)
    }

    /// The chart's elements, best first, in the figure's own pixels.
    pub fn detect_elements(&mut self, img: &Picture, stop: &Stop) -> Result<Vec<Detection>, String> {
        if let Some(found) = self.seen.on(img) {
            return Ok(found);
        }
        let found = self.detect_raw(img, stop).map_err(|e| About::Axes.sentence(&e, stop))?;
        self.seen.keep(img, &found);
        Ok(found)
    }

    /// Where each plot of a picture with several of them is, row by row. Fewer than two: nothing to split.
    pub fn find_panels(&mut self, img: &Picture, stop: &Stop) -> Result<Vec<IBox>, String> {
        let (width, height) = (img.width as f64, img.height as f64);
        let pieces = pieces(plottracer_engine::picture_axes::Picture { data: img.data, width: img.width, height: img.height });
        // one plot and what surrounds it: the detector need not be asked
        if pieces.len() < 2 && self.seen.on(img).is_some_and(|d| d.iter().filter(|d| d.cls == "plot_area" && d.score >= DETECTION_AT).count() < 2) {
            return Ok(Vec::new());
        }
        let mut seen = Vec::new();
        for p in &pieces {
            let v = piece_view(p, width, height);
            let rect = CropRect { x: v.x0, y: v.y0, width: v.x1 - v.x0, height: v.y1 - v.y0 };
            let cut = crop_image(img.data, img.width, img.height, &rect).ok_or("Could not prepare a part of the picture to be looked at.")?;
            let part = Picture::new(&cut.data, cut.width, cut.height).ok_or("Could not prepare a part of the picture to be looked at.")?;
            let mut found = self.detect_raw(&part, stop).map_err(|e| About::Axes.sentence(&e, stop))?;
            for d in &mut found {
                let b = d.r#box;
                d.r#box = IBox { x0: b.x0 + v.x0, y0: b.y0 + v.y0, x1: b.x1 + v.x0, y1: b.y1 + v.y0 };
            }
            seen.push(found);
        }
        Ok(panels(&pieces, &seen, width, height))
    }

    fn detect_raw(&mut self, img: &Picture, stop: &Stop) -> Result<Vec<Detection>, String> {
        if self.figdet.is_none() {
            self.figdet = Some(Model::load(&self.dirs.figdet.join("detector.onnx"), Place::Measured, &self.gpu, stop)?);
        }
        figdet::detect(self.figdet.as_mut().ok_or("the detector did not start")?, img, stop)
    }

    /// Every marker on the figure, surest first, in the figure's own pixels.
    pub fn see_markers(&mut self, img: &Picture, stop: &Stop) -> Result<Vec<SeenMarker>, String> {
        self.see_raw(img, stop).map_err(|e| About::Axes.sentence(&e, stop))
    }

    fn see_raw(&mut self, img: &Picture, stop: &Stop) -> Result<Vec<SeenMarker>, String> {
        if self.markers.is_none() {
            self.markers = Some(Model::load(&self.dirs.markers.join("markers.onnx"), Place::Cpu, &self.gpu, stop)?);
        }
        markers::see(self.markers.as_mut().ok_or("the marker reader did not start")?, img, stop)
    }

    /// Each drawn bar as one box, whatever its fill.
    pub fn detect_bars(&mut self, img: &Picture, stop: &Stop) -> Result<Vec<SeenBar>, String> {
        Ok(self.detect_elements(img, stop)?.into_iter().filter(|d| d.cls == "bar").map(|d| SeenBar { r#box: d.r#box, score: d.score }).collect())
    }

    /// The classifiers' raw scores: our own (`model` says which one the folder holds), and Docling's.
    pub fn classify(&mut self, model: &OwnModel, img: &Picture, stop: &Stop) -> Result<(Vec<f64>, Vec<f64>), String> {
        self.classify_raw(model.side, img, stop).map_err(|e| About::GraphType.sentence(&e, stop))
    }

    fn classify_raw(&mut self, side: usize, img: &Picture, stop: &Stop) -> Result<(Vec<f64>, Vec<f64>), String> {
        if self.figtype.is_none() {
            let load = |name: &str| Model::load(&self.dirs.figtype.join(name), Place::Measured, &self.gpu, stop);
            self.figtype = Some((load("own.onnx")?, load("docling.onnx")?));
        }
        let (own, docling) = self.figtype.as_mut().ok_or("the classifiers did not start")?;
        figtype::classify(side, own, docling, img, stop)
    }

    /// The graph type to suggest for a figure, if it has one worth suggesting.
    pub fn suggest_type(&mut self, img: &Picture, stop: &Stop) -> Result<GraphTypeSuggestion, String> {
        let (own, docling) = self.classify(&OWN, img, stop)?;
        Ok(suggest_graph_type(&OWN, &own, &docling))
    }

    /// The axes of a picture from its labels: the detector finds the plot area and the tick labels, each label's crop
    /// is read (a tall one also turned a quarter each way), and so is the strip along each axis.
    pub fn read_picture_axes(&mut self, img: &Picture, stop: &Stop) -> Result<AxesFromLabels, String> {
        let dets = self.detect_elements(img, stop)?;
        self.read_axes_from(img, &dets, stop)
    }

    /// The same, from detections already in hand.
    pub fn read_axes_from(&mut self, img: &Picture, dets: &[Detection], stop: &Stop) -> Result<AxesFromLabels, String> {
        let (w, h) = (img.width as f64, img.height as f64);
        let crop_reads = self.read_crops(img, &label_crops(dets, w, h), stop)?;
        let mut band_words = Vec::new();
        for b in label_bands(dets, w, h) {
            let read = match crop_for_ocr(img.data, img.width, img.height, &rect_of(&b.r#box), 0) {
                Some(crop) => unless_ended(self.read_crop(&upscale_by(&crop, b.factor as usize), true, stop), stop)?,
                None => None,
            };
            let words = read.map(|r| r.words).unwrap_or_default();
            band_words.push(words.into_iter().map(|w| BandWord { text: w.text, confidence: w.confidence, bbox: ibox(&w.bbox) }).collect());
        }
        let src = plottracer_engine::picture_axes::Picture { data: img.data, width: img.width, height: img.height };
        let axes = picture_axes(dets, &crop_reads, &band_words, w, h, Some(src));
        let dets = &with_key_labels(dets, src);
        let crops = key_crops(dets, w, h);
        let key_reads = self.read_crops(img, &crops, stop)?;
        let mut axes = AxesFromLabels { key: key_from_labels(dets, &crops, &key_reads, src), ..axes };
        if axes.bars.len() > 1 && !axes.x.ok() && !axes.y.ok() {
            if let Some(scale) = scale_of_bars(&axes.bars, &self.numbers_on(img, stop)?) {
                axes.take_bar_scale(&scale);
            }
        }
        Ok(axes)
    }

    /// Every number printed anywhere on the figure.
    fn numbers_on(&mut self, img: &Picture, stop: &Stop) -> Result<Vec<NumberAt>, String> {
        let whole = IBox { x0: 0.0, y0: 0.0, x1: img.width as f64, y1: img.height as f64 };
        let Some(crop) = crop_for_ocr(img.data, img.width, img.height, &rect_of(&whole), 0) else { return Ok(Vec::new()) };
        let words = unless_ended(self.read_crop(&crop, true, stop), stop)?.map(|r| r.words).unwrap_or_default();
        Ok(words.iter().filter_map(|w| NumberAt::read(&w.text, ibox(&w.bbox))).collect())
    }

    /// Each label's reads, one a turn.
    fn read_crops(&mut self, img: &Picture, crops: &[LabelCrop], stop: &Stop) -> Result<Vec<Vec<CropRead>>, String> {
        let mut crop_reads = Vec::new();
        let src = plottracer_engine::picture_axes::Picture { data: img.data, width: img.width, height: img.height };
        for c in crops {
            let mut reads = Vec::new();
            if let Some(power) = self.read_power(src, c, stop)? {
                crop_reads.push(vec![power]);
                continue;
            }
            for &turn in &c.turns {
                // the turn was measured counterclockwise; the crop turns clockwise
                let quarter = match turn {
                    90 => 3,
                    270 => 1,
                    _ => 0,
                };
                let Some(crop) = crop_for_ocr(img.data, img.width, img.height, &rect_of(&c.r#box), quarter) else { continue };
                if let Some(r) = unless_ended(self.read_crop(&crop, false, stop), stop)? {
                    reads.push(CropRead { text: r.text, confidence: r.confidence });
                }
            }
            crop_reads.push(reads);
        }
        Ok(crop_reads)
    }

    /// A label printed as a power of ten, its exponent raised: read in its two parts.
    fn read_power(&mut self, src: plottracer_engine::picture_axes::Picture, c: &LabelCrop, stop: &Stop) -> Result<Option<CropRead>, String> {
        let Some((base, exponent)) = power_crops(src, &c.r#box) else { return Ok(None) };
        let mut part = |crop: &OcrCrop| unless_ended(self.read_crop(&upscale_for_ocr(crop, OCR_MIN_HEIGHT), false, stop), stop);
        let Some(base) = part(&base)?.filter(|b| b.text.trim() == "10") else { return Ok(None) };
        let Some(exponent) = part(&exponent)? else { return Ok(None) };
        Ok(power_text(&base.text, &exponent.text).map(|text| CropRead { text, confidence: base.confidence.min(exponent.confidence) }))
    }

    /// Every word in a part of the picture, with its box in the picture's pixels. `whiten` blanks colored ink first,
    /// so a legend's samples are not read as text.
    pub fn read_region_words(&mut self, img: &Picture, rect: &CropRect, whiten: bool, stop: &Stop) -> Result<Vec<plottracer_engine::legend_read::OcrWord>, String> {
        let mut crop = crop_for_ocr(img.data, img.width, img.height, rect, 0).ok_or("That box is not inside the figure.")?;
        if whiten {
            whiten_colour(&mut crop.data);
        }
        let read = self.read_crop(&crop, false, stop)?;
        let (sx, sy) = (rect.width / crop.width as f64, rect.height / crop.height as f64);
        let home = |b: &WordBox| IBox { x0: rect.x + b.x0 * sx, y0: rect.y + b.y0 * sy, x1: rect.x + b.x1 * sx, y1: rect.y + b.y1 * sy };
        Ok(read.words.into_iter().map(|w| plottracer_engine::legend_read::OcrWord { bbox: home(&w.bbox), text: w.text }).collect())
    }

    /// The center and the axes of a spider chart: from all the words of the figure, and where those have no scale from
    /// the number of each ring, looked for where it stands.
    pub fn read_spider_axes(&mut self, img: &Picture, stop: &Stop) -> Result<Option<SpiderRead>, String> {
        let whole = CropRect { x: 0.0, y: 0.0, width: img.width as f64, height: img.height as f64 };
        let mut words = self.read_region_words(img, &whole, false, stop)?;
        let src = PixelSource { data: img.data, width: img.width, height: img.height };
        let Some(mut read) = read_spider(&src, &words) else { return Ok(None) };
        if read.center.is_some() {
            return Ok(Some(read));
        }
        for side in number_places(&src, &read, &words) {
            let had = words.len();
            for (place, crop) in side {
                let crop = upscale_for_ocr(&crop, OCR_MIN_HEIGHT);
                let Some(crop) = Picture::new(&crop.data, crop.width, crop.height) else { continue };
                let text = self.read_text(&crop, true, stop)?.text;
                words.extend(place.number(&text));
            }
            rescale(&src, &mut read, &words);
            if read.center.is_some() {
                break;
            }
            words.truncate(had);
        }
        Ok(Some(read))
    }

    /// One contour label, already turned upright, isolated and margined. Confidence is 0 to 1.
    pub fn read_label_crop(&mut self, crop: &Picture, stop: &Stop) -> Result<(String, f64), String> {
        let r = self.read_text(crop, true, stop)?;
        Ok((r.text, r.confidence / 100.0))
    }

    /// Read a whole row of category labels at one angle, and file each word under its tick. When no angle is given it
    /// is the one the row reads best at, scored by confidence times length: the mean confidence alone is not
    /// comparable, because the number of words changes with the angle.
    pub fn read_band(&mut self, img: &Picture, band: &Band, stop: &Stop) -> Result<BandReading, String> {
        let crop = crop_for_ocr(img.data, img.width, img.height, &band.rect, 0).ok_or("That box is not on the figure.")?;
        let straightened = |radians: f64, larger: usize| {
            let s = deskew_band(&crop.data, crop.width, crop.height, radians);
            let up = upscale_for_ocr(&OcrCrop { data: s.data.clone(), width: s.width, height: s.height }, OCR_MIN_HEIGHT);
            let up = if up.height == s.height { upscale_by(&up, larger) } else { up };
            (s, up)
        };
        let mut larger = 1;
        let angle = match band.angle_radians {
            Some(a) => a,
            None => {
                let mut ended = None;
                let mut look = |larger: usize, sure: &mut bool| {
                    find_band_angle(
                        |radians| {
                            if ended.is_some() {
                                return 0.0;
                            }
                            match unless_ended(self.read_crop(&straightened(radians, larger).1, false, stop), stop) {
                                Ok(r) => r.map_or(0.0, |r| {
                                    *sure |= r.words.iter().any(|w| w.confidence >= SURE_WORD && unlike_characters(&w.text) >= 2.0);
                                    r.words.iter().map(|w| w.confidence * unlike_characters(&w.text)).sum()
                                }),
                                Err(e) => {
                                    ended = Some(e);
                                    0.0
                                }
                            }
                        },
                        15.0,
                        5.0,
                    )
                };
                let mut sure = false;
                let mut found = look(1, &mut sure);
                // small print is overlooked at its own size, and strokes are read for it at a wrong angle
                if !sure {
                    if let Some(again) = look(2, &mut sure).filter(|_| sure) {
                        found = Some(again);
                        larger = 2;
                    }
                }
                if let Some(e) = ended {
                    return Err(e);
                }
                found.ok_or(EMPTY_AT_ANY_ANGLE)?.radians
            }
        };
        let (straight, scaled) = straightened(angle, larger);
        let factor = if straight.height == 0 { 1.0 } else { scaled.height as f64 / straight.height as f64 };
        let words: Vec<OcrWord> = self
            .read_crop(&scaled, false, stop)?
            .words
            .into_iter()
            .map(|w| OcrWord { bbox: WordBox { x0: w.bbox.x0 / factor, y0: w.bbox.y0 / factor, x1: w.bbox.x1 / factor, y1: w.bbox.y1 / factor }, ..w })
            .collect();
        let home = |x: f64, y: f64| {
            let (cx, cy) = straight.to_source(x, y);
            (cx + band.rect.x, cy + band.rect.y)
        };
        let proposals = words_to_ticks(&words, home, &band.dividers, band.along, band.axis_at);
        if proposals.is_empty() {
            return Err(EMPTY_BAND.into());
        }
        Ok(BandReading { proposals, angle_radians: angle })
    }

    /// Once an answer is out: the GPU trials that are waiting, one model at a time.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn idle(&mut self, limit: std::time::Duration) {
        for m in self.figdet.iter_mut().chain(self.figtype.iter_mut().flat_map(|(a, b)| [a, b])) {
            m.try_gpu(limit);
        }
        crate::runtime::hand_back();
    }

    /// Whether any model runs on the GPU.
    pub fn on_gpu(&self) -> bool {
        self.figdet.iter().chain(self.figtype.iter().flat_map(|(a, b)| [a, b])).any(Model::on_gpu)
    }
}

/// One read of many: a failed one counts for nothing, as in today's app, but a request that was given up ends.
fn unless_ended<T>(r: Result<T, String>, stop: &Stop) -> Result<Option<T>, String> {
    match r {
        Err(_) if stop.cancelled() => Err(CANCELLED.into()),
        r => Ok(r.ok()),
    }
}

fn ibox(b: &WordBox) -> IBox {
    IBox { x0: b.x0, y0: b.y0, x1: b.x1, y1: b.y1 }
}

/// The recognizer's characters, held as code points; 0 is the blank between two of the same letter.
fn characters(path: &Path) -> Result<Vec<String>, String> {
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let bytes = crate::runtime::file_text(path).map_err(|e| format!("the model file {name} could not be read ({e})"))?;
    let points: Vec<u32> = serde_json::from_slice(&bytes).map_err(|e| format!("the model file {name} is damaged ({e})"))?;
    Ok(points.into_iter().map(|c| char::from_u32(c).filter(|_| c != 0).map(String::from).unwrap_or_default()).collect())
}
