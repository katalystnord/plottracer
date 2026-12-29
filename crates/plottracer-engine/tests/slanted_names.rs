//! Names of several words printed at a slant: each word belongs to the name it is part of, however far down the slant.
use plottracer_engine::ocr_words_to_ticks::{words_to_ticks, Along, OcrWord, WordBox};

/// Names that end at their ticks, 60 px apart from x = 130 on, 10 px under an axis at y = 300, turned by `degrees`
/// (upward to the right). The reader's frame is the figure turned level.
fn read(names: &[&str], degrees: f64) -> Vec<(usize, String)> {
    let (s, c) = degrees.to_radians().sin_cos();
    // a figure point, from one in the level frame
    let home = |x: f64, y: f64| (c * x + s * y, -s * x + c * y);
    let level = |x: f64, y: f64| (c * x - s * y, s * x + c * y);
    let mut words = Vec::new();
    for (k, name) in names.iter().enumerate() {
        let (mut right, top) = level(130.0 + 60.0 * k as f64, 310.0);
        for w in name.split(' ').rev() {
            let wide = 8.0 * w.len() as f64;
            words.push(OcrWord { text: w.into(), confidence: 95.0, bbox: WordBox { x0: right - wide, y0: top, x1: right, y1: top + 12.0 } });
            right -= wide + 5.0;
        }
    }
    let dividers: Vec<(f64, f64)> = (0..=names.len()).map(|k| (100.0 + 60.0 * k as f64, 300.0)).collect();
    words_to_ticks(&words, home, &dividers, Along::X, 300.0).into_iter().map(|r| (r.category_index, r.text)).collect()
}

#[test]
fn each_word_stays_with_its_name_at_any_slant() {
    let names = ["Acetone", "Ethyl acetate", "Fresh from the press", "Methanol", "Diethyl ether"];
    let want: Vec<(usize, String)> = names.iter().enumerate().map(|(i, n)| (i, n.to_string())).collect();
    for degrees in [20.0, 30.0, 45.0, 60.0, 90.0] {
        assert_eq!(read(&names, degrees), want, "{degrees} degrees");
    }
}
