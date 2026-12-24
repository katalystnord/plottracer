//! A legend whose samples are drawn in two inks: the entries are told apart by the one that differs.

use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_engine::legend_read::{entry_of, tell_apart_by_second_ink, LegendEntry, SampleKind};

const W: usize = 200;
const ROW: usize = 20;
const BLACK: [u8; 3] = [0, 0, 0];
const BLUE: [u8; 3] = [70, 115, 165];
const RED: [u8; 3] = [175, 70, 68];

/// One entry a row: a line of 40 px in its color, a marker of 9 px in its own on the middle, the name beside it.
fn legend(rows: &[([u8; 3], [u8; 3])]) -> (Vec<u8>, Vec<LegendEntry>) {
    let h = ROW * rows.len();
    let mut px = vec![255u8; W * h * 4];
    let mut entries = Vec::new();
    for (i, (line, marker)) in rows.iter().enumerate() {
        let mid = i * ROW + 10;
        let mut put = |x: usize, y: usize, c: [u8; 3]| px[(y * W + x) * 4..][..3].copy_from_slice(&c);
        // the line's edges are half paper, as a drawn line's are
        let edge = line.map(|v| v / 2 + 127);
        (10..50).for_each(|x| [(mid - 1, edge), (mid, *line), (mid + 1, edge)].into_iter().for_each(|(y, c)| put(x, y, c)));
        (26..35).for_each(|x| (mid - 4..mid + 5).for_each(|y| put(x, y, *marker)));
        let at = |x0: f64, x1: f64| IBox { x0, y0: mid as f64 - 6.0, x1, y1: mid as f64 + 6.0 };
        entries.push((format!("series {i}"), at(56.0, 120.0), at(9.0, 51.0)));
    }
    let entries = entries.into_iter().map(|(n, text, sample)| entry_of(n, text, sample, &px, W, h)).collect();
    (px, entries)
}

fn told(rows: &[([u8; 3], [u8; 3])]) -> (Vec<LegendEntry>, Vec<LegendEntry>) {
    let (px, before) = legend(rows);
    let mut after = before.clone();
    tell_apart_by_second_ink(&mut after, &px, W, ROW * rows.len());
    (before, after)
}

fn is(e: &LegendEntry, c: [u8; 3]) -> bool {
    e.colour.is_some_and(|got| got.iter().zip(c).all(|(g, w)| (g - w as f64).abs() < 12.0))
}

#[test]
fn black_markers_on_lines_of_a_color_each_are_told_apart_by_their_lines() {
    let (before, after) = told(&[(BLUE, BLACK), (RED, BLACK)]);
    assert!(before.iter().all(|e| is(e, BLACK)), "{before:?}");
    assert!(is(&after[0], BLUE) && is(&after[1], RED), "{after:?}");
    assert!(after.iter().all(|e| e.sample == Some(SampleKind::Line)));
}

/// Small markers, whose fill is too little of the sample to be taken for it.
#[test]
fn a_marker_of_its_own_color_on_a_black_line_is_the_entry_s() {
    let (px, mut entries) = legend(&[(BLACK, BLUE), (BLACK, RED), (BLACK, BLACK)]);
    for e in &mut entries {
        // read by the line, as a sample is whose marker is small or patterned
        (e.colour, e.sample) = (Some([0.0; 3]), Some(SampleKind::Line));
        e.sample_box = Some(IBox { x0: 9.0, x1: 51.0, y0: e.text_box.y0, y1: e.text_box.y1 });
    }
    tell_apart_by_second_ink(&mut entries, &px, W, ROW * 3);
    assert!(is(&entries[0], BLUE) && is(&entries[1], RED) && is(&entries[2], BLACK), "{entries:?}");
    assert_eq!(entries.iter().map(|e| e.sample).collect::<Vec<_>>(), [Some(SampleKind::Marker), Some(SampleKind::Marker), Some(SampleKind::Line)]);
    let b = entries[0].sample_box.unwrap();
    assert!(b.x0 >= 24.0 && b.x1 <= 36.0, "the marker alone: {b:?}");
}

#[test]
fn entries_already_told_apart_or_with_no_second_ink_stay_as_they_are() {
    for rows in [vec![(BLUE, BLUE), (RED, RED)], vec![(BLACK, BLACK), (BLACK, BLACK)], vec![(BLUE, BLACK), (BLUE, BLACK)]] {
        let (before, after) = told(&rows);
        assert_eq!(before, after);
    }
}
