//! Small PDFs written here, for what no paper in the repository has.

use plottracer_pdf::PdfFile;

fn pdf(font: &str, text: &str) -> PdfFile {
    let content = format!("BT /F1 10 Tf 100 200 Td {text} Tj ET");
    let parts = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 300] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".into(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        font.into(),
    ];
    file(&parts)
}

fn file(parts: &[String]) -> PdfFile {
    let mut out = String::from("%PDF-1.4\n");
    let mut at = Vec::new();
    for (i, p) in parts.iter().enumerate() {
        at.push(out.len());
        out += &format!("{} 0 obj\n{p}\nendobj\n", i + 1);
    }
    let start = out.len();
    out += &format!("xref\n0 {}\n0000000000 65535 f \n", at.len() + 1);
    for a in &at {
        out += &format!("{a:010} 00000 n \n");
    }
    out += &format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF", at.len() + 1);
    PdfFile::open(out.into_bytes()).unwrap()
}

#[test]
fn letters_named_by_number_are_read() {
    let f = pdf("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /FirstChar 1 /LastChar 4 /Widths [700 550 400 550] /Encoding << /Type /Encoding /Differences [1 /C82 /C117 /C176 /cent] >> >>", "<01020304>");
    let t = f.text_items(1).unwrap();
    assert_eq!((t[0].str.as_str(), t[0].width), ("Ru\u{b0}\u{a2}", 22.0));
    // one that is no decimal number makes them all hexadecimal
    let f = pdf("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /FirstChar 1 /LastChar 2 /Widths [700 550] /Encoding << /Type /Encoding /Differences [1 /C52 /C6F] >> >>", "<0102>");
    assert_eq!(f.text_items(1).unwrap()[0].str, "Ro");
}

#[test]
fn a_letter_outside_the_widths_takes_no_room() {
    let f = pdf("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /FirstChar 65 /LastChar 65 /Widths [600] /Encoding /WinAnsiEncoding >>", "(AB\\255)");
    let t = f.text_items(1).unwrap();
    assert_eq!((t[0].str.as_str(), t[0].width), ("AB-", 6.0));
}

/// Each form draws the next one twice: a few hundred bytes that would be drawn a million times and more.
#[test]
fn forms_that_double_at_every_level_are_given_up() {
    let depth = 21;
    let mut parts = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 300] /Contents 4 0 R /Resources << /XObject << /X 5 0 R >> >> >>".into(),
        "<< /Length 5 >>\nstream\n/X Do\nendstream".into(),
    ];
    for i in 0..depth {
        let body = if i + 1 == depth { "0 0 m 9 9 l S".to_string() } else { "/X Do /X Do".into() };
        parts.push(format!("<< /Type /XObject /Subtype /Form /BBox [0 0 400 300] /Resources << /XObject << /X {} 0 R >> >> /Length {} >>\nstream\n{body}\nendstream", 6 + i, body.len()));
    }
    let read = file(&parts).read(1, &|| false).unwrap();
    assert!(read.drawing.shapes.is_empty(), "half a drawing would pass for the whole of it: {}", read.drawing.shapes.len());
}

/// Held against what pdf.js 4.10 answers for the same letters in the same file.
#[test]
fn hebrew_and_arabic_come_out_in_reading_order() {
    for (names, read) in [
        ("alef bet gimel dalet", "\u{5d3}\u{5d2}\u{5d1}\u{5d0}"),
        ("one two space uni05D0 uni05D1 uni05D2", "\u{5d2}\u{5d1}\u{5d0} 12"),
        ("T i m e space i n space h o u r s uni05D0 uni05D1", "Time in hours\u{5d1}\u{5d0}"),
        ("parenleft m m parenright space uni05D0 uni05D1", "(mm) \u{5d1}\u{5d0}"),
        ("uni0627 uni0628 uni062A space three five", "35 \u{62a}\u{628}\u{627}"),
        ("uni05D0 uni05D1 space one period five percent", "1.5% \u{5d1}\u{5d0}"),
        ("T i m e", "Time"),
    ] {
        let n = names.split(' ').count();
        let glyphs: String = names.split(' ').map(|g| format!(" /{g}")).collect();
        let font = format!("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /FirstChar 1 /LastChar {n} /Widths [{}] /Encoding << /Type /Encoding /Differences [1{glyphs}] >> >>", "500 ".repeat(n));
        let codes: String = (1..=n).map(|i| format!("{i:02X}")).collect();
        let t = pdf(&font, &format!("<{codes}>")).text_items(1).unwrap();
        assert_eq!((t[0].str.as_str(), t[0].width), (read, 5.0 * n as f64), "{names}");
    }
}

/// A box or a stamp someone added to the page is on its picture, as every PDF viewer shows it.
#[test]
fn what_an_annotation_draws_is_on_the_picture() {
    let drawn = "1 0 0 rg 0 0 20 10 re f";
    for (flags, seen) in [("", [255, 0, 0]), ("/F 2", [255, 255, 255])] {
        let f = file(&[
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 300] /Annots [4 0 R] >>".into(),
            format!("<< /Type /Annot /Subtype /Square /Rect [100 100 200 200] {flags} /AP << /N 5 0 R >> >>"),
            format!("<< /Type /XObject /Subtype /Form /BBox [0 0 20 10] /Length {} >>\nstream\n{drawn}\nendstream", drawn.len()),
        ]);
        let p = f.picture(1).unwrap();
        let at = |x: f64, y: f64| {
            let (x, y) = ((x / 400.0 * p.width as f64) as usize, (y / 300.0 * p.height as f64) as usize);
            p.rgba[(y * p.width + x) * 4..][..3].to_vec()
        };
        assert_eq!((at(150.0, 150.0), at(50.0, 150.0)), (seen.to_vec(), vec![255; 3]), "{flags}");
    }
}
