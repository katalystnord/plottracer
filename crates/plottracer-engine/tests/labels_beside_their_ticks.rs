//! Numbers a journal printed over again beside their ticks, every one by the same step.
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_engine::picture_axes::{picture_axes, CropRead, Detection, Picture};

const W: usize = 720;
const H: usize = 430;

/// Where the X axis's numbers are placed: the axis runs from 50 to 450 at y = 375, with a drawn tick 6 px long at each
/// of `ticks`, and a number 28 wide printed under each of `numbers`.
fn placed(ticks: &[usize], numbers: &[usize]) -> Vec<f64> {
    placed_wide(ticks, &numbers.iter().map(|&n| (n, 14)).collect::<Vec<_>>())
}

/// The same with half of each number's width.
fn placed_wide(ticks: &[usize], numbers: &[(usize, usize)]) -> Vec<f64> {
    let mut px = vec![255u8; W * H * 4];
    let mut ink = |x0: usize, y0: usize, x1: usize, y1: usize| {
        for y in y0..=y1 {
            for x in x0..=x1 {
                px[(y * W + x) * 4..(y * W + x) * 4 + 3].fill(0);
            }
        }
    };
    ink(50, 375, 450, 376);
    ink(50, 12, 51, 376);
    for &t in ticks {
        ink(t, 377, t + 1, 382);
    }
    for &(n, half) in numbers {
        ink(n - half, 388, n + half, 402);
    }
    let det = |cls: &str, x0: usize, y0: usize, x1: usize, y1: usize| Detection { cls: cls.into(), r#box: IBox { x0: x0 as f64, y0: y0 as f64, x1: x1 as f64, y1: y1 as f64 }, score: 0.9 };
    let mut dets = vec![det("plot_area", 50, 12, 450, 375)];
    dets.extend(numbers.iter().map(|&(n, half)| det("x_tick_label", n - half - 1, 387, n + half + 1, 403)));
    let reads: Vec<_> = (0..numbers.len()).map(|k| vec![CropRead { text: format!("{}", 100 * (k + 1)), confidence: 99.0 }]).collect();
    let x = picture_axes(&dets, &reads, &[], W as f64, H as f64, Some(Picture { data: &px, width: W, height: H })).x;
    assert!(x.ok(), "{:?}", x.outcome);
    x.pairs.iter().map(|p| p.tick[0].round()).collect()
}

const TICKS: [usize; 5] = [90, 165, 240, 315, 390];

fn moved(by: i64) -> Vec<usize> {
    TICKS.iter().map(|&t| (t as i64 + by) as usize).collect()
}

fn near(got: &[f64], want: &[usize]) -> bool {
    got.len() == want.len() && got.iter().zip(want).all(|(g, w)| (g - *w as f64).abs() <= 1.0)
}

#[test]
fn numbers_all_moved_by_one_step_stand_at_the_ticks_they_were_moved_from() {
    for by in [-13, -7, 7, 13] {
        let got = placed(&TICKS, &moved(by));
        assert!(near(&got, &TICKS), "moved {by}: {got:?}");
    }
}

#[test]
fn numbers_that_begin_at_their_ticks_are_put_there_long_ones_and_short_ones() {
    let numbers: Vec<_> = TICKS.iter().zip([15, 15, 12, 12, 12]).map(|(&t, half)| (t + half, half)).collect();
    let got = placed_wide(&TICKS, &numbers);
    assert!(near(&got, &TICKS), "{got:?}");
}

#[test]
fn numbers_with_other_marks_beside_them_lead_as_ever() {
    // a tick between every two numbers, each over its own space
    let between = moved(30);
    assert!(near(&placed(&between, &TICKS), &TICKS));
    // small ticks beside the large ones
    let small: Vec<usize> = (0..9).map(|k| 78 + 37 * k).collect();
    let numbers = moved(0);
    assert!(near(&placed(&small, &numbers), &numbers));
    // one number out of its place is set aside, and says nothing about the others
    let mut one = moved(0);
    one[2] += 6;
    assert!(near(&placed(&TICKS, &one), &[90, 165, 315, 390]));
}
