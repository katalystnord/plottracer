//! Bars and legend samples drawn here, as the figures of a paper fill them.

use plottracer_core::algorithms::bar_fill::{fill_of, whose_fill, Fill, Whose};
use plottracer_core::algorithms::find_lines::ink::Box;

const W: usize = 400;
const H: usize = 200;

type Paint = fn(usize, usize) -> [u8; 3];

const WHITE: Paint = |_, _| [255; 3];
const BLACK: Paint = |_, _| [0; 3];
const GRAY: Paint = |_, _| [128; 3];
const RISING: Paint = |x, y| if (x + y) % 6 < 2 { [0; 3] } else { [255; 3] };
const FALLING: Paint = |x, y| if (x + 600 - y) % 6 < 2 { [0; 3] } else { [255; 3] };
const LEVEL: Paint = |_, y| if y % 6 < 2 { [0; 3] } else { [255; 3] };
const DOTS: Paint = |x, y| if x % 6 < 2 && y % 6 < 2 { [0; 3] } else { [255; 3] };
const BLUE: Paint = |_, _| [60, 90, 200];
const BLUE_HATCHED: Paint = |x, y| if (x + y) % 6 < 2 { [255; 3] } else { [60, 90, 200] };

/// A box with a black outline this thick, filled so.
fn drawn(rgba: &mut [u8], b: [usize; 4], outline: usize, fill: Paint) -> Box {
    for y in b[1]..b[3] {
        for x in b[0]..b[2] {
            let rim = x < b[0] + outline || y < b[1] + outline || x + outline >= b[2] || y + outline >= b[3];
            rgba[(y * W + x) * 4..][..3].copy_from_slice(&if rim { [0; 3] } else { fill(x, y) });
        }
    }
    Box { x0: b[0] as f64, y0: b[1] as f64, x1: b[2] as f64, y1: b[3] as f64 }
}

/// Small samples and tall bars of these fills: whose each bar is.
fn told(fills: &[Paint], outline: usize) -> Vec<Whose> {
    let mut rgba = vec![255; W * H * 4];
    let samples: Vec<Fill> = fills.iter().enumerate().map(|(i, f)| drawn(&mut rgba, [10 + i * 40, 5, 28 + i * 40, 17], outline, *f)).collect::<Vec<_>>().iter().map(|b| fill_of(&rgba, W, H, b).unwrap()).collect();
    let bars: Vec<Box> = fills.iter().enumerate().map(|(i, f)| drawn(&mut rgba, [13 + i * 40, 40 + i * 7, 38 + i * 40, 190], outline, *f)).collect();
    // an error bar down the middle of every bar's upper half
    for b in &bars {
        let x = ((b.x0 + b.x1) / 2.0) as usize;
        (b.y0 as usize - 15..b.y0 as usize + 15).for_each(|y| rgba[(y * W + x) * 4..][..3].fill(0));
    }
    bars.iter().map(|b| whose_fill(&fill_of(&rgba, W, H, b).unwrap(), &samples)).collect()
}

#[test]
fn a_bar_goes_to_the_entry_with_its_fill() {
    let each = |n: usize| (0..n).map(Whose::Entry).collect::<Vec<_>>();
    assert_eq!(told(&[WHITE, BLACK, GRAY], 1), each(3), "outlined white is a fill like any other");
    assert_eq!(told(&[BLUE, BLUE_HATCHED], 1), each(2), "a plain and a hatched bar in one color");
    assert_eq!(told(&[RISING, FALLING, LEVEL, DOTS, WHITE, BLACK], 1), each(6), "patterns of one ink");
    assert_eq!(told(&[WHITE, GRAY, RISING], 3), each(3), "thick outlines darken no fill");
}

#[test]
fn what_no_fill_tells_apart_is_said_so() {
    assert_eq!(told(&[GRAY, GRAY], 1), [Whose::Either(0, 1), Whose::Either(0, 1)]);
    let mut rgba = vec![255; W * H * 4];
    let of = |rgba: &mut Vec<u8>, b, f| {
        let b = drawn(rgba, b, 1, f);
        fill_of(rgba, W, H, &b).unwrap()
    };
    let (sample, bar) = (of(&mut rgba, [10, 5, 28, 17], BLUE), of(&mut rgba, [10, 40, 40, 190], WHITE));
    assert_eq!(whose_fill(&bar, &[sample]), Whose::Nobodys, "white is not blue");
    assert_eq!(whose_fill(&bar, &[]), Whose::Nobodys);
    assert!(fill_of(&rgba, W, H, &Box { x0: 5.0, y0: 5.0, x1: 6.0, y1: 90.0 }).is_none(), "too thin to have one");
}
