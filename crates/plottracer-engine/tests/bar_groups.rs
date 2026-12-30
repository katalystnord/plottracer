//! 3.8, bars: which boxes are bars, before any color is asked for. Bars 20 px wide stand on y = 100, on a plot from
//! x = 50 to 250.
use plottracer_core::algorithms::detected_bars::{BarBox, DetectedBarProposal};
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_core::algorithms::segment_fill::Point2D;
use plottracer_engine::bar_groups::{bar_groups, BarPlot};

const PLOT: BarPlot = BarPlot { area: IBox { x0: 50.0, y0: 0.0, x1: 250.0, y1: 100.0 }, lying: false, baseline: Some(100.0), slack: 3.0 };

fn read(more: &[([f64; 4], f64)]) -> usize {
    let sure = [([60.0, 40.0, 80.0, 100.0], 0.9), ([120.0, 30.0, 140.0, 100.0], 0.9)];
    let of = |b: &([f64; 4], f64)| DetectedBarProposal { x0: b.0[0], y0: b.0[1], x1: b.0[2], y1: b.0[3], score: b.1 };
    let upright = PLOT.bars(&sure.iter().chain(more).map(of).collect::<Vec<_>>()).len() - 2;
    // the same figure lying down
    let turned = |b: &([f64; 4], f64)| of(&([b.0[1], b.0[0], b.0[3], b.0[2]], b.1));
    let lying = BarPlot { area: IBox { x0: 0.0, y0: 50.0, x1: 100.0, y1: 250.0 }, lying: true, ..PLOT };
    assert_eq!(lying.bars(&sure.iter().chain(more).map(turned).collect::<Vec<_>>()).len() - 2, upright, "lying down");
    upright
}

#[test]
fn an_unsure_bar_is_one_where_it_is_as_the_others_are() {
    assert_eq!(read(&[([180.0, 50.0, 200.0, 100.0], 0.3)]), 1);
    assert_eq!(read(&[([180.0, 50.0, 200.0, 100.0], 0.1)]), 0, "hardly seen at all");
    assert_eq!(read(&[([180.0, 50.0, 190.0, 100.0], 0.3)]), 0, "half as thick");
    assert_eq!(read(&[([180.0, 20.0, 200.0, 60.0], 0.3)]), 0, "in the air");
    assert_eq!(read(&[([62.0, 50.0, 82.0, 100.0], 0.3)]), 0, "a second look at the first bar");
}

#[test]
fn an_unsure_piece_of_a_stack_stands_on_the_one_below_it() {
    assert_eq!(read(&[([60.0, 20.0, 80.0, 39.0], 0.3), ([60.0, 5.0, 80.0, 19.0], 0.3)]), 2, "each on the next");
    assert_eq!(read(&[([60.0, 37.0, 80.0, 40.0], 0.3)]), 0, "a sliver is the bar's edge");
}

#[test]
fn the_first_and_last_bar_can_lie_past_the_plots_edge() {
    assert_eq!(read(&[([245.0, 50.0, 265.0, 100.0], 0.9)]), 1);
    assert_eq!(read(&[([245.0, 20.0, 265.0, 40.0], 0.9)]), 0, "but not off the baseline, as a legend's swatch does");
    assert_eq!(read(&[([290.0, 50.0, 310.0, 100.0], 0.9)]), 0, "nor further off than it is wide");
}

/// Bars 20 px wide on y = 100, each `(height, color)`, and which series each is given to.
fn series_of(bars: &[(usize, [u8; 3])]) -> Vec<usize> {
    let (w, h) = (40 * bars.len() + 40, 120);
    let mut rgba = vec![255; w * h * 4];
    let boxes: Vec<BarBox> = bars.iter().enumerate().map(|(i, (tall, c))| {
        let x0 = 20 + 40 * i;
        (100 - tall..100).for_each(|y| (x0..x0 + 20).for_each(|x| rgba[(y * w + x) * 4..][..3].copy_from_slice(c)));
        BarBox { start: Point2D { x: x0 as f64, y: (100 - tall) as f64 }, end: Point2D { x: (x0 + 20) as f64, y: 100.0 } }
    }).collect();
    let groups = bar_groups(&boxes, false, &rgba, w, h);
    boxes.iter().map(|b| groups.iter().position(|g| g.bars.contains(b)).expect("no bar is lost")).collect()
}

#[test]
fn bars_of_nearly_one_color_are_one_series_and_all_there() {
    assert_eq!(series_of(&[(60, [0, 100, 200]), (50, [0, 132, 200]), (40, [200, 60, 0])]), [0, 0, 1]);
}

#[test]
fn a_bar_too_short_to_show_its_color_is_no_series_of_its_own() {
    assert_eq!(series_of(&[(60, [0, 0, 0]), (50, [0, 0, 0]), (3, [110, 110, 110])]), [0, 0, 0]);
    assert_eq!(series_of(&[(60, [0, 0, 0]), (50, [220, 0, 0]), (3, [240, 90, 90])]), [0, 1, 1], "nearest in color");
}
