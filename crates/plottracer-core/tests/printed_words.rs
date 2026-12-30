//! Words printed in a plot are taken out before its lines are looked for. Cases: docs/v3.8-word-cases.md.
use plottracer_core::algorithms::plot_grid::Area;
use plottracer_core::algorithms::printed_words::{is_word, without_words};

const W: usize = 100;
const H: usize = 60;
const WORD: Area = Area { x0: 30, y0: 20, x1: 60, y1: 34 };

/// Black where `on` says so.
fn picture(on: impl Fn(usize, usize) -> bool) -> Vec<u8> {
    (0..W * H).flat_map(|p| if on(p % W, p / W) { [0, 0, 0, 255] } else { [255; 4] }).collect()
}
fn letter(x: usize, y: usize) -> bool {
    (22..32).contains(&y) && [34, 35, 42, 43, 50, 51].contains(&x)
}
fn black(p: &[u8]) -> usize {
    p.chunks(4).filter(|c| c[0] < 128).count()
}

#[test]
fn the_letters_of_a_word_go() {
    assert_eq!(black(&without_words(&picture(letter), W, H, [255.0; 3], &[(WORD, false)], &[])), 0);
}

#[test]
fn a_line_through_a_word_stays_whole() {
    let line = |x: usize, y: usize| y == 60 - x / 2 - 8 || (y == 27 && x > 5 && x < 95);
    let read = without_words(&picture(|x, y| letter(x, y) || line(x, y)), W, H, [255.0; 3], &[(WORD, false)], &[]);
    assert!((6..95).all(|x| read[(27 * W + x) * 4] < 128), "the line has gaps");
}

#[test]
fn ink_outside_the_words_is_as_it_was() {
    let marker = |x: usize, y: usize| (70..76).contains(&x) && (24..30).contains(&y);
    assert_eq!(black(&without_words(&picture(|x, y| letter(x, y) || marker(x, y)), W, H, [255.0; 3], &[(WORD, false)], &[])), 36);
}

#[test]
fn a_row_of_markers_is_no_word() {
    assert!(is_word("Control") && is_word("765") && is_word("p<0.05"));
    assert!(!is_word("\u{25cf}15") && !is_word("@\u{d7}00&"), "a marker was read with it");
    assert!(is_word("\u{25cf}Bi2Te3"), "a name is sure enough");
    assert!(!is_word("ooo") && !is_word("0") && !is_word("-") && !is_word("xX"));
}

/// Letters 10 high at y = 22, in a box from 20 to 34.
#[test]
fn a_marker_beside_its_name_or_under_it_stays() {
    let ring = |x: usize, y: usize, at: (usize, usize)| {
        let d = (x as f64 - at.0 as f64).hypot(y as f64 - at.1 as f64);
        (1.0..2.0).contains(&d)
    };
    let read = |at: (usize, usize), seen: &[[f64; 2]]| {
        let p = picture(|x, y| letter(x, y) || ring(x, y, at));
        let only = black(&picture(|x, y| ring(x, y, at)));
        let left = black(&without_words(&p, W, H, [255.0; 3], &[(WORD, false)], seen));
        assert!(left == 0 || left == only, "{left} of {only}");
        left > 0
    };
    assert!(read((58, 27), &[[58.0, 27.0]]), "beside it, and seen as a marker");
    assert!(!read((58, 27), &[]), "an o at the end of the name");
    assert!(!read((39, 27), &[[39.0, 27.0]]), "an o in the name, whatever it was taken for");
    assert!(read((45, 37), &[]), "under it");
}

#[test]
fn a_letter_between_two_words_goes_with_its_row() {
    // where the words end was guessed: a letter stands on the edge of each
    let words = [(Area { x0: 30, y0: 20, x1: 42, y1: 34 }, false), (Area { x0: 51, y0: 20, x1: 60, y1: 34 }, false)];
    assert_eq!(black(&without_words(&picture(letter), W, H, [255.0; 3], &words, &[])), 0);
}

#[test]
fn two_rows_close_together_both_go() {
    let rows = |x: usize, y: usize| letter(x, y) || letter(x, y.wrapping_sub(13));
    let words = [(WORD, false), (Area { y0: 33, y1: 47, ..WORD }, false)];
    assert_eq!(black(&without_words(&picture(rows), W, H, [255.0; 3], &words, &[])), 0);
}

#[test]
fn an_upright_name_goes_too() {
    let up = Area { x0: 20, y0: 10, x1: 34, y1: 50 };
    let letter = |x: usize, y: usize| (22..32).contains(&x) && [14, 15, 22, 23, 30, 31, 45, 46].contains(&y);
    assert_eq!(black(&without_words(&picture(letter), W, H, [255.0; 3], &[(up, true)], &[])), 0);
}

/// A blue curve that swings was read as "Momeni", 396 px tall in a plot of 445, and taken out.
#[test]
fn letters_nearly_as_tall_as_the_plot_are_none() {
    use plottracer_core::algorithms::printed_words::may_be_print;
    assert!(!may_be_print(396.0, 445.0));
    assert!(may_be_print(24.0, 445.0) && may_be_print(24.0, 150.0));
}
