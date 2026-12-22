//! Each way a TIFF stores a picture, against what today's app makes of it (`rust/golden/gen/tiff.gen.ts`).

use plottracer_engine::base64::base64_to_bytes;
use plottracer_pdf::tiff_pages::TiffFile;
use serde_json::Value;

#[test]
fn a_page_of_a_tiff_looks_as_in_todays_app() {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../golden/data");
    let all: Value = serde_json::from_slice(&std::fs::read(data.join("tiff.json")).unwrap()).unwrap();
    let mut wrong = Vec::new();
    for case in all["cases"].as_array().unwrap() {
        let name = case["file"].as_str().unwrap();
        let file = TiffFile::open(std::fs::read(data.join("tiff").join(name)).unwrap()).unwrap();
        let pages = case["pages"].as_array().unwrap();
        assert_eq!(file.page_count(), pages.len(), "{name}");
        for (i, want) in pages.iter().enumerate() {
            let got = match file.picture(i + 1) {
                Ok(p) => p,
                Err(e) => {
                    wrong.push(format!("{name} p{}: {e}", i + 1));
                    continue;
                }
            };
            assert_eq!((Some(got.width as u64), Some(got.height as u64)), (want["width"].as_u64(), want["height"].as_u64()), "{name}");
            let rgba = base64_to_bytes(want["rgba"].as_str().unwrap()).unwrap();
            // utif2 leaves the last pixel of a CMYK page without color or cover: it reads one byte past the end for it
            let seen = if name == "cmyk.tif" { rgba.len() - 4 } else { rgba.len() };
            let most = got.rgba[..seen].iter().zip(&rgba).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
            // two JPEG readers may round a sample differently
            if most > if name.contains("jpeg") { 4 } else { 0 } {
                wrong.push(format!("{name} p{}: a sample differs by {most}", i + 1));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn what_is_no_tiff_or_no_page_is_refused() {
    assert!(TiffFile::open(b"II*\0 and nothing more".to_vec()).is_err());
    assert!(TiffFile::open(Vec::new()).is_err());
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../golden/data/tiff");
    let bytes = std::fs::read(data.join("three-pages.tif")).unwrap();
    let f = TiffFile::open(bytes.clone()).unwrap();
    assert!(f.picture(0).is_err() && f.picture(4).is_err());
    // cut short anywhere: an answer or a refusal, never a stop
    for n in (0..bytes.len()).step_by(97) {
        if let Ok(f) = TiffFile::open(bytes[..n].to_vec()) {
            for p in 1..=f.page_count() {
                let _ = f.picture(p);
            }
        }
    }
}
