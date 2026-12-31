//! The frame of the plot, in pieces between its ticks, is no marker. Cases: docs/v3.8-autotrace-cases.md.

use plottracer_core::algorithms::blob_detect::BlobDetectOptions;
use plottracer_core::algorithms::color_filter::{ColorFilterMode, FilterRegion};
use plottracer_engine::blob_detect_run::run_blob_detect;

const W: usize = 240;
const H: usize = 160;

fn fill(rgba: &mut [u8], x: std::ops::Range<usize>, y: std::ops::Range<usize>, c: [u8; 3]) {
    for y in y {
        for x in x.clone() {
            rgba[(y * W + x) * 4..][..3].copy_from_slice(&c);
        }
    }
}

#[test]
fn pieces_of_the_frame_are_no_markers_and_a_marker_on_it_is() {
    let mut rgba = vec![255; W * H * 4];
    let ink = [170, 120, 120];
    // the frame's gray edge, broken by black ticks, below and at the left
    fill(&mut rgba, 20..220, 139..140, ink);
    fill(&mut rgba, 20..21, 10..140, ink);
    (60..220).step_by(40).for_each(|x| fill(&mut rgba, x..x + 1, 132..140, [0, 0, 0]));
    (20..140).step_by(30).for_each(|y| fill(&mut rgba, 20..28, y..y + 1, [0, 0, 0]));
    // two markers in the plot, and one that stands on the frame
    for (x, y) in [(90, 40), (150, 80), (200, 136)] {
        fill(&mut rgba, x - 3..x + 4, y - 3..y + 4, ink);
    }
    let region = FilterRegion { x: 20.0, y: 10.0, width: 200.0, height: 130.0 };
    let opts = BlobDetectOptions { min_diameter: Some(3.0), ..Default::default() };
    let got = run_blob_detect(&rgba, W, H, ink.map(f64::from), 40.0, ColorFilterMode::Foreground, Some(&region), opts).unwrap();
    let at: Vec<(f64, f64)> = got.points.iter().map(|p| (p.x.round(), p.y.round())).collect();
    assert_eq!(at.len(), 3, "{at:?}");
    for (x, y) in [(90.0, 40.0), (150.0, 80.0), (200.0, 136.0)] {
        assert!(at.iter().any(|p| (p.0 - x).abs() <= 1.0 && (p.1 - y).abs() <= 1.0), "nothing at {x}, {y}: {at:?}");
    }
}
