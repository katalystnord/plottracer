//! The operators of a content stream with their arguments, given out by pdf.js's rules (`EvaluatorPreprocessor` in
//! pdf.js 4.10): an unknown word is passed over and what stood before it stays; too many arguments, and the first
//! ones are set aside; too few, and those set aside fill in; still too few, and the operator is dropped.

use hayro::hayro_interpret::hayro_syntax::content::UntypedIter;
use hayro::hayro_interpret::hayro_syntax::object::{Object, Stream};

/// An argument, in no one's memory but its own.
#[derive(Clone, Debug, PartialEq)]
pub enum Arg {
    Num(f64),
    Name(Vec<u8>),
    Text(Vec<u8>),
    List(Vec<Arg>),
    Dict,
    /// A picture written into the content itself.
    Picture(Picture),
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Picture {
    pub has_size: bool,
    /// Painted in the fill color through its bits: ink, not a picture.
    pub mask: bool,
}

impl Arg {
    pub fn num(&self) -> f64 {
        if let Arg::Num(n) = self { *n } else { f64::NAN }
    }

    pub fn name(&self) -> Option<&[u8]> {
        if let Arg::Name(n) = self { Some(n) } else { None }
    }

    fn of(o: &Object<'_>) -> Option<Arg> {
        Some(match o {
            Object::Null(_) => return None,
            Object::Number(n) => Arg::Num(n.as_f64()),
            Object::Name(n) => Arg::Name(n.to_vec()),
            Object::String(s) => Arg::Text(s.as_bytes().to_vec()),
            Object::Array(a) => Arg::List(a.iter::<Object<'_>>().filter_map(|o| Arg::of(&o)).collect()),
            Object::Dict(_) => Arg::Dict,
            Object::Stream(s) => Arg::Picture(picture_of(s)),
            Object::Boolean(_) => Arg::Other,
        })
    }
}

pub fn picture_of(s: &Stream<'_>) -> Picture {
    let d = s.dict();
    let size = |short: &str, long: &str| d.get::<f64>(short).or_else(|| d.get::<f64>(long)).is_some_and(|v| v != 0.0);
    let mask = d.get::<bool>("IM").or_else(|| d.get::<bool>("ImageMask")).unwrap_or(false);
    Picture { has_size: size("W", "Width") && size("H", "Height"), mask }
}

/// Every operator by its name in the file: how many arguments it takes, and whether fewer or more will do.
macro_rules! ops {
    ($($name:ident $text:literal $n:literal $var:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Op { $($name),* }
        fn spec(text: &[u8]) -> Option<(Op, usize, bool)> {
            $(if text == $text { return Some((Op::$name, $n, $var)); })*
            None
        }
    };
}

ops! {
    LineTo b"l" 2 false; MoveTo b"m" 2 false; Curve b"c" 6 false; Curve2 b"v" 4 false; Curve3 b"y" 4 false;
    Close b"h" 0 false; Rectangle b"re" 4 false; Stroke b"S" 0 false; CloseStroke b"s" 0 false; Fill b"f" 0 false;
    FillOld b"F" 0 false; EoFill b"f*" 0 false; FillStroke b"B" 0 false; EoFillStroke b"B*" 0 false;
    CloseFillStroke b"b" 0 false; CloseEoFillStroke b"b*" 0 false; EndPath b"n" 0 false; Clip b"W" 0 false;
    EoClip b"W*" 0 false; Save b"q" 0 false; Restore b"Q" 0 false; Transform b"cm" 6 false;
    LineWidth b"w" 1 false; Cap b"J" 1 false; Join b"j" 1 false; Miter b"M" 1 false; Dash b"d" 2 false;
    Intent b"ri" 1 false; Flatness b"i" 1 false; GState b"gs" 1 false; BeginText b"BT" 0 false; EndText b"ET" 0 false;
    CharSpacing b"Tc" 1 false; WordSpacing b"Tw" 1 false; HScale b"Tz" 1 false; Leading b"TL" 1 false;
    Font b"Tf" 2 false; RenderMode b"Tr" 1 false; Rise b"Ts" 1 false; MoveText b"Td" 2 false;
    LeadingMoveText b"TD" 2 false; TextMatrix b"Tm" 6 false; NextLine b"T*" 0 false; ShowText b"Tj" 1 false;
    ShowSpaced b"TJ" 1 false; NextLineShow b"'" 1 false; NextLineSpacingShow b"\"" 3 false; CharWidth b"d0" 2 false;
    CharWidthBounds b"d1" 6 false; StrokeSpace b"CS" 1 false; FillSpace b"cs" 1 false; StrokeColor b"SC" 4 true;
    StrokeColorN b"SCN" 33 true; FillColor b"sc" 4 true; FillColorN b"scn" 33 true; StrokeGray b"G" 1 false;
    FillGray b"g" 1 false; StrokeRgb b"RG" 3 false; FillRgb b"rg" 3 false; StrokeCmyk b"K" 4 false;
    FillCmyk b"k" 4 false; Shading b"sh" 1 false; InlinePicture b"BI" 1 false; XObject b"Do" 1 false;
    MarkPoint b"MP" 1 false; MarkPointProps b"DP" 2 false; BeginMarked b"BMC" 1 false;
    BeginMarkedProps b"BDC" 2 false; EndMarked b"EMC" 0 false; BeginCompat b"BX" 0 false; EndCompat b"EX" 0 false;
}

/// The content stream is broken past reading on: what was read before stands.
#[derive(Debug)]
pub struct Broken;

const MAX_ARGS: usize = 33;
const MAX_BAD_PATH_OPS: usize = 10;

pub struct Ops<'a> {
    from: UntypedIter<'a>,
    args: Vec<Arg>,
    set_aside: Vec<Arg>,
    bad_path_ops: usize,
}

impl<'a> Ops<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Ops { from: UntypedIter::new(data), args: Vec::new(), set_aside: Vec::new(), bad_path_ops: 0 }
    }

    /// The next operator and its arguments; None at the end.
    pub fn next(&mut self) -> Result<Option<(Op, Vec<Arg>)>, Broken> {
        loop {
            let Some(i) = self.from.next() else { return Ok(None) };
            self.args.extend(i.operands().filter_map(Arg::of));
            if self.args.len() > MAX_ARGS {
                return Err(Broken);
            }
            let Some((op, count, variable)) = spec(i.operator) else { continue };
            let is_path = matches!(op, Op::MoveTo | Op::LineTo | Op::Curve | Op::Curve2 | Op::Curve3 | Op::Close | Op::Rectangle | Op::Stroke | Op::CloseStroke | Op::Fill | Op::FillOld | Op::EoFill | Op::FillStroke | Op::EoFillStroke | Op::CloseFillStroke | Op::CloseEoFillStroke | Op::EndPath);
            if !is_path {
                self.bad_path_ops = 0;
            }
            if !variable {
                if self.args.len() > count {
                    let spare = self.args.len() - count;
                    self.set_aside.extend(self.args.drain(..spare));
                }
                while self.args.len() < count {
                    let Some(a) = self.set_aside.pop() else { break };
                    self.args.insert(0, a);
                }
                if self.args.len() < count {
                    if is_path {
                        self.bad_path_ops += 1;
                        if self.bad_path_ops > MAX_BAD_PATH_OPS {
                            return Err(Broken);
                        }
                    }
                    self.args.clear();
                    continue;
                }
            }
            return Ok(Some((op, std::mem::take(&mut self.args))));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(s: &str) -> Vec<(Op, Vec<Arg>)> {
        let mut o = Ops::new(s.as_bytes());
        std::iter::from_fn(|| o.next().ok().flatten()).collect()
    }

    #[test]
    fn too_many_too_few_and_unknown() {
        let n = |v: &[f64]| v.iter().map(|&x| Arg::Num(x)).collect::<Vec<_>>();
        // the surplus is taken from the front, and lent to the next operator that lacks one
        assert_eq!(all("7 1 2 m 3 l"), [(Op::MoveTo, n(&[1.0, 2.0])), (Op::LineTo, n(&[7.0, 3.0]))]);
        assert_eq!(all("3 l 1 2 m"), [(Op::MoveTo, n(&[1.0, 2.0]))]);
        assert_eq!(all("1 what 2 m"), [(Op::MoveTo, n(&[1.0, 2.0]))]);
    }

    #[test]
    fn a_stream_of_broken_paths_is_given_up() {
        let mut o = Ops::new(b"1 l 1 l 1 l 1 l 1 l 1 l 1 l 1 l 1 l 1 l 1 l 1 2 m");
        assert!(o.next().is_err());
    }
}
