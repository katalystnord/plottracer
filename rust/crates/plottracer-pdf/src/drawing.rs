//! A page's drawing operators, as pdf.js 4.10's `getOperatorList` gives them (Apache-2.0), for the engine's
//! `pdf_drawing::read_drawing`: that reader is today's app's own, so what is read stays the same. Only what it reads
//! is written out. Two things pdf.js lists are left out, as neither is drawn on the page itself: what an annotation
//! draws, and the shapes inside a soft mask.

use crate::color::Space;
use crate::content::{Arg, Broken, Op, Ops, Picture};
use crate::content::picture_of;
use hayro::hayro_interpret::hayro_syntax::object::{Array, Dict, Name, Object};
use hayro::hayro_interpret::hayro_syntax::page::Resources;
use plottracer_engine::pdf_drawing::{PdfOperatorList, PdfOps};
use serde_json::{json, Value};
use std::rc::Rc;

/// Forms in forms: past this a file is only going round in circles.
pub const MAX_FORMS: usize = 24;

/// What a page may draw through its forms: a form that calls another twice, and that one again, doubles at every
/// level. A figure that draws each marker as a form has tens of thousands.
#[derive(Default)]
pub struct Forms {
    drawn: usize,
    bytes: usize,
}

impl Forms {
    /// Counts one more; false once there are too many.
    pub fn one_more(&mut self, bytes: usize) -> bool {
        self.drawn += 1;
        self.bytes += bytes;
        self.drawn <= 500_000 && self.bytes <= 1 << 30
    }
}


/// pdf.js's numbers for the operators written out.
const TABLE: [(&str, f64); 31] = [
    ("setLineWidth", 2.0), ("setDash", 6.0), ("setGState", 9.0), ("save", 10.0), ("restore", 11.0), ("transform", 12.0),
    ("moveTo", 13.0), ("lineTo", 14.0), ("curveTo", 15.0), ("curveTo2", 16.0), ("curveTo3", 17.0), ("closePath", 18.0),
    ("rectangle", 19.0), ("stroke", 20.0), ("closeStroke", 21.0), ("fill", 22.0), ("eoFill", 23.0), ("fillStroke", 24.0),
    ("eoFillStroke", 25.0), ("closeFillStroke", 26.0), ("closeEOFillStroke", 27.0), ("endPath", 28.0), ("clip", 29.0),
    ("eoClip", 30.0), ("setStrokeRGBColor", 58.0), ("setFillRGBColor", 59.0), ("paintFormXObjectBegin", 74.0),
    ("paintFormXObjectEnd", 75.0), ("paintImageXObject", 85.0), ("paintInlineImageXObject", 86.0), ("constructPath", 91.0),
];

pub fn table() -> PdfOps {
    TABLE.iter().map(|(n, v)| (n.to_string(), *v)).collect()
}

fn number(op: &str) -> f64 {
    TABLE.iter().find(|(n, _)| *n == op).map_or(f64::NAN, |t| t.1)
}

#[derive(Clone)]
struct Colors {
    fill: Rc<Space>,
    stroke: Rc<Space>,
    /// Set by the file, not only the gray it starts in.
    fill_named: bool,
    stroke_named: bool,
}

pub struct Walk<'s> {
    pub out: PdfOperatorList,
    stop: &'s dyn Fn() -> bool,
    stopped: bool,
    forms: Forms,
    /// The path being built is the last thing written: what comes next joins it.
    in_path: bool,
    steps: usize,
}

impl<'s> Walk<'s> {
    pub fn new(stop: &'s dyn Fn() -> bool) -> Self {
        Walk { out: PdfOperatorList::default(), stop, stopped: false, forms: Forms::default(), in_path: false, steps: 0 }
    }

    fn put(&mut self, op: &str, args: Value) {
        self.in_path = false;
        self.out.fn_array.push(number(op));
        self.out.args_array.push(args);
    }

    fn path(&mut self, op: &str, args: &[Arg], in_text: bool) {
        let fresh = !self.in_path;
        if fresh {
            if in_text {
                self.put("save", Value::Null);
            }
            self.put("constructPath", json!([[], []]));
            self.in_path = true;
        }
        if let Some(Value::Array(a)) = self.out.args_array.last_mut() {
            if let [Value::Array(ops), Value::Array(at)] = a.as_mut_slice() {
                ops.push(json!(number(op)));
                at.extend(args.iter().map(|a| json!(a.num())));
            }
        }
        if fresh && in_text {
            self.put("restore", Value::Null);
        }
    }

    fn picture(&mut self, p: Picture) {
        match p {
            Picture { has_size: false, .. } => {}
            Picture { mask: true, .. } => self.in_path = false,
            _ => self.put("paintImageXObject", Value::Null),
        }
    }

    pub fn page(&mut self, data: &[u8], res: &Resources<'_>) {
        let gray = Rc::new(Space::Gray);
        let start = Colors { fill: gray.clone(), stroke: gray, fill_named: false, stroke_named: false };
        self.stream(data, res, start, 0);
    }

    fn stream(&mut self, data: &[u8], res: &Resources<'_>, start: Colors, depth: usize) {
        let mut saved: Vec<Colors> = Vec::new();
        let _ = self.operators(data, res, start, &mut saved, depth);
        for _ in saved {
            self.put("restore", Value::Null);
        }
    }

    fn operators(&mut self, data: &[u8], res: &Resources<'_>, mut now: Colors, saved: &mut Vec<Colors>, depth: usize) -> Result<(), Broken> {
        let mut ops = Ops::new(data);
        let mut in_text = false;
        while let Some((op, args)) = ops.next()? {
            self.steps += 1;
            // once told to stop, the forms around this one stop too
            self.stopped |= self.steps % 1024 == 0 && (self.stop)();
            if self.stopped {
                return Err(Broken);
            }
            let nums = || Value::Array(args.iter().map(|a| json!(a.num())).collect());
            let values = || args.iter().map(Arg::num).collect::<Vec<f64>>();
            match op {
                Op::MoveTo => self.path("moveTo", &args, in_text),
                Op::LineTo => self.path("lineTo", &args, in_text),
                Op::Curve => self.path("curveTo", &args, in_text),
                Op::Curve2 => self.path("curveTo2", &args, in_text),
                Op::Curve3 => self.path("curveTo3", &args, in_text),
                Op::Close => self.path("closePath", &args, in_text),
                Op::Rectangle => self.path("rectangle", &args, in_text),
                Op::Stroke => self.put("stroke", Value::Null),
                Op::CloseStroke => self.put("closeStroke", Value::Null),
                Op::Fill | Op::FillOld => self.put("fill", Value::Null),
                Op::EoFill => self.put("eoFill", Value::Null),
                Op::FillStroke => self.put("fillStroke", Value::Null),
                Op::EoFillStroke => self.put("eoFillStroke", Value::Null),
                Op::CloseFillStroke => self.put("closeFillStroke", Value::Null),
                Op::CloseEoFillStroke => self.put("closeEOFillStroke", Value::Null),
                Op::EndPath => self.put("endPath", Value::Null),
                Op::Clip => self.put("clip", Value::Null),
                Op::EoClip => self.put("eoClip", Value::Null),
                Op::Save => {
                    saved.push(now.clone());
                    self.put("save", Value::Null);
                }
                Op::Restore => {
                    if let Some(s) = saved.pop() {
                        now = s;
                    }
                    self.put("restore", Value::Null);
                }
                Op::Transform => self.put("transform", nums()),
                Op::LineWidth => self.put("setLineWidth", nums()),
                Op::Dash => self.put("setDash", json!([dashes(&args[0]), null])),
                Op::GState => self.graphics_state(&args[0], res),
                Op::BeginText => {
                    in_text = true;
                    self.in_path = false;
                }
                Op::EndText => {
                    in_text = false;
                    self.in_path = false;
                }
                Op::FillSpace => {
                    now.fill = space(&args[0], res);
                    now.fill_named = true;
                }
                Op::StrokeSpace => {
                    now.stroke = space(&args[0], res);
                    now.stroke_named = true;
                }
                // a pattern leaves the last plain color standing
                Op::FillColorN if now.fill.is_pattern() || !now.fill_named && !plain(&args) => self.in_path = false,
                Op::StrokeColorN if now.stroke.is_pattern() || !now.stroke_named && !plain(&args) => self.in_path = false,
                Op::FillColor | Op::StrokeColor if (if op == Op::FillColor { &now.fill } else { &now.stroke }).is_pattern() => return Err(Broken),
                Op::FillColor | Op::FillColorN => self.fill(now.fill.rgb(&values())),
                Op::StrokeColor | Op::StrokeColorN => self.stroke(now.stroke.rgb(&values())),
                Op::FillGray | Op::FillRgb | Op::FillCmyk => {
                    now.fill = plain_space(op);
                    now.fill_named = true;
                    self.fill(now.fill.rgb(&values()));
                }
                Op::StrokeGray | Op::StrokeRgb | Op::StrokeCmyk => {
                    now.stroke = plain_space(op);
                    now.stroke_named = true;
                    self.stroke(now.stroke.rgb(&values()));
                }
                Op::InlinePicture => {
                    if let Arg::Picture(p) = args[0] {
                        self.picture(p);
                    }
                }
                Op::XObject => {
                    let Some(name) = args[0].name() else { continue };
                    let Some(x) = res.get_x_object(&Name::new_unescaped(name)) else { continue };
                    let d = x.dict();
                    match d.get::<Name<'_>>("Subtype").as_deref() {
                        Some(b"Form") if depth < MAX_FORMS => {
                            let Ok(inner) = x.decoded_data() else { continue };
                            if !self.forms.one_more(inner.len()) {
                                // half a drawing would be read as the whole of it: the page is a picture then
                                self.out = PdfOperatorList::default();
                                self.stopped = true;
                                return Err(Broken);
                            }
                            let own = d.get::<Dict<'_>>("Resources").map(Resources::new);
                            self.put("paintFormXObjectBegin", json!([matrix(d), null]));
                            self.stream(&inner, own.as_ref().unwrap_or(res), now.clone(), depth + 1);
                            self.put("paintFormXObjectEnd", Value::Null);
                        }
                        Some(b"Image") => self.picture(picture_of(&x)),
                        _ => {}
                    }
                }
                Op::MarkPoint | Op::MarkPointProps | Op::BeginCompat | Op::EndCompat => {}
                _ => self.in_path = false,
            }
        }
        Ok(())
    }

    fn fill(&mut self, c: [u8; 3]) {
        self.put("setFillRGBColor", json!(c));
    }

    fn stroke(&mut self, c: [u8; 3]) {
        self.put("setStrokeRGBColor", json!(c));
    }

    fn graphics_state(&mut self, name: &Arg, res: &Resources<'_>) {
        let Some(g) = name.name().and_then(|n| res.get_ext_g_state(&Name::new_unescaped(n))) else { return };
        let mut set = Vec::new();
        for k in g.keys() {
            match k.as_ref() {
                b"LW" | b"CA" | b"ca" => set.push(json!([k.as_str(), g.get::<f64>(k.as_ref())])),
                b"D" => {
                    let lengths = g.get::<Array<'_>>("D").and_then(|a| a.flex_iter().next::<Array<'_>>());
                    set.push(json!(["D", [lengths.map(|l| l.iter::<f64>().collect::<Vec<f64>>()), null]]));
                }
                b"LC" | b"LJ" | b"ML" | b"RI" | b"FL" | b"Font" | b"BM" | b"SMask" | b"TR" => set.push(json!([k.as_str(), null])),
                _ => {}
            }
        }
        if !set.is_empty() {
            self.put("setGState", json!([set]));
        }
    }
}

/// A form's own matrix, six numbers or none.
pub fn matrix(d: &Dict<'_>) -> Option<[f64; 6]> {
    let m: Vec<f64> = d.get::<Array<'_>>("Matrix")?.iter::<f64>().collect();
    m.try_into().ok()
}

fn dashes(a: &Arg) -> Value {
    if let Arg::List(l) = a { l.iter().map(|v| json!(v.num())).collect() } else { Value::Null }
}

fn plain(args: &[Arg]) -> bool {
    args.iter().all(|a| matches!(a, Arg::Num(_)))
}

fn space(a: &Arg, res: &Resources<'_>) -> Rc<Space> {
    let named = a.name().and_then(|n| Space::parse(&Object::Name(Name::new_unescaped(n)), res));
    named.unwrap_or_else(|| Rc::new(Space::Gray))
}

fn plain_space(op: Op) -> Rc<Space> {
    Rc::new(match op {
        Op::FillRgb | Op::StrokeRgb => Space::Rgb,
        Op::FillCmyk | Op::StrokeCmyk => Space::Cmyk,
        _ => Space::Gray,
    })
}
