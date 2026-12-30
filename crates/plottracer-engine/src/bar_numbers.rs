//! The numbers a figure prints on its bars: which number is whose, and whether they are the bars' values at all. Sample
//! sizes, p-values and shares of something else stand there too. New in 3.8. Cases: docs/v3.8-bar-cases.md.

use plottracer_core::algorithms::find_lines::ink::Box as IBox;

use crate::printed_value::{Printed, LINE};

/// A bar as it is drawn, px: its two sides across, and where it starts and ends along the value axis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrawnBar {
    pub across: (f64, f64),
    pub from: f64,
    pub to: f64,
    /// Another bar stands on its end, so a number past it is not its own.
    pub covered: bool,
}

/// A number read somewhere on the figure.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NumberAt {
    pub number: Printed,
    /// Where it begins with a 1, what it is without: the edge of a bar it touches is read as one.
    pub without_one: Option<Printed>,
    pub at: IBox,
}

impl NumberAt {
    pub fn read(text: &str, at: IBox) -> Option<NumberAt> {
        let t = text.trim();
        Some(NumberAt { number: Printed::parse(t)?, without_one: t.strip_prefix('1').and_then(Printed::parse), at })
    }
}

/// What the numbers say.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BarNumbers {
    /// The value of each bar whose number is what is drawn.
    pub values: Vec<Option<f64>>,
    /// The number of each bar that has one, and it is not what is drawn.
    pub wrong: Vec<(usize, Printed)>,
    /// The zeros printed where no bar is: their place across.
    pub zeros: Vec<f64>,
}

/// How far past the end of its bar a number may stand, as a part of its own height: over an error bar's cap too.
const PAST_THE_END: f64 = 3.0;
/// A bar shorter than this part of the axis agrees with nearly any small number, and says nothing of what they are.
const SAYS_NOTHING: f64 = 0.05;
/// What a small picture may be out by, px.
const LEAST: f64 = 2.0;

/// The number that stands on or past the end of each bar: the nearest to its end, one to a bar.
fn whose(bars: &[DrawnBar], numbers: &[NumberAt], lying: bool) -> Vec<Option<usize>> {
    let mut near: Vec<(f64, usize, usize)> = Vec::new();
    for (k, NumberAt { at: b, .. }) in numbers.iter().enumerate() {
        let tall = b.y1 - b.y0;
        let (across, along) = if lying { ((b.y0, b.y1), (b.x0, b.x1)) } else { ((b.x0, b.x1), (b.y0, b.y1)) };
        let c = (across.0 + across.1) / 2.0;
        // two numbers set so close that they were read as one are neither bar's
        let middles = bars.iter().map(|b| (b.across.0 + b.across.1) / 2.0).filter(|m| (across.0..=across.1).contains(m));
        let (first, last) = middles.fold((f64::INFINITY, f64::NEG_INFINITY), |m, x| (m.0.min(x), m.1.max(x)));
        if last - first > tall {
            continue;
        }
        for (i, bar) in bars.iter().enumerate() {
            let aside = (bar.across.0 - c).max(c - bar.across.1);
            // printed turned, or wider than a thin bar, its middle is still over it
            if aside > 0.25 * (bar.across.1 - bar.across.0) {
                continue;
            }
            // how far past the end it starts, and how far inside it stops
            let out = if bar.to >= bar.from { along.0 - bar.to } else { bar.to - along.1 };
            let middle = (along.0 + along.1) / 2.0;
            let inside = middle >= bar.from.min(bar.to) && middle <= bar.from.max(bar.to);
            let off = if inside {
                -out
            } else if !bar.covered && out > -0.5 * (along.1 - along.0) && out <= PAST_THE_END * tall {
                out.max(0.0)
            } else {
                continue;
            };
            near.push((off + aside.max(0.0), i, k));
        }
    }
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut own: Vec<Option<usize>> = vec![None; bars.len()];
    for (_, i, k) in near {
        if own[i].is_none() && !own.contains(&Some(k)) {
            own[i] = Some(k);
        }
    }
    own
}

/// The numbers on these bars. `end_of` is where a bar would end, px, if a number were its value; `axis` is how long the
/// value axis is, px. None where they are not the bars' values: fewer than two, or less than most, of those on bars long
/// enough to tell are what is drawn.
pub fn numbers_on_bars(bars: &[DrawnBar], numbers: &[NumberAt], lying: bool, axis: f64, end_of: impl Fn(usize, f64) -> f64) -> Option<BarNumbers> {
    let own = whose(bars, numbers, lying);
    let is_of = |i: usize, p: &Printed| {
        let at = end_of(i, p.value);
        let rounding = (end_of(i, p.value + p.rounding) - at).abs();
        (at - bars[i].to).abs() <= (LINE * axis).max(LEAST) + rounding
    };
    let asked: Vec<(usize, Printed)> = own.iter().enumerate().filter_map(|(i, k)| {
        let n = numbers[(*k)?];
        Some((i, n.without_one.filter(|p| !is_of(i, &n.number) && is_of(i, p)).unwrap_or(n.number)))
    }).collect();
    let tells = |i: usize| (bars[i].to - bars[i].from).abs() > SAYS_NOTHING * axis;
    let (yes, all) = asked.iter().filter(|(i, _)| tells(*i)).fold((0, 0), |n, (i, p)| (n.0 + usize::from(is_of(*i, p)), n.1 + 1));
    if yes < 2.min(bars.len()) || yes * 2 <= all {
        return None;
    }
    let mut read = BarNumbers { values: vec![None; bars.len()], ..Default::default() };
    for (i, p) in asked {
        if is_of(i, &p) { read.values[i] = Some(p.value) } else { read.wrong.push((i, p)) }
    }
    // the bars start on one line, and a zero stands on it with no bar
    let foot = bars.iter().find(|b| tells_foot(bars, b)).map(|b| b.from);
    for (k, NumberAt { at: b, .. }) in numbers.iter().enumerate().filter(|(_, n)| n.number.value == 0.0) {
        let tall = b.y1 - b.y0;
        let (c, along) = if lying { ((b.y0 + b.y1) / 2.0, (b.x0, b.x1)) } else { ((b.x0 + b.x1) / 2.0, (b.y0, b.y1)) };
        let clear = bars.iter().all(|o| c < o.across.0 || c > o.across.1);
        let on_it = foot.is_some_and(|f| (f - (along.0 + along.1) / 2.0).abs() <= (along.1 - along.0) / 2.0 + PAST_THE_END * tall && inside_plot(bars, f, along));
        if !own.contains(&Some(k)) && clear && on_it {
            read.zeros.push(c);
        }
    }
    Some(read)
}

/// A value axis no number stands along, as the numbers on the bars have it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarScale {
    pub lying: bool,
    /// Where the bars start, which is zero, and where the longest that fits ends, px.
    pub foot: f64,
    pub end: f64,
    /// The number printed on that one.
    pub value: f64,
}

/// The scale the bars are drawn to, by the numbers on them: all start on one line, and most, three at least where there
/// are three, are as long as their number says.
pub fn scale_of_bars(bars: &[IBox], numbers: &[NumberAt]) -> Option<BarScale> {
    let way = |lying: bool| {
        let drawn: Vec<DrawnBar> = bars.iter().map(|b| if lying { DrawnBar { across: (b.y0, b.y1), from: b.x0, to: b.x1, covered: false } } else { DrawnBar { across: (b.x0, b.x1), from: b.y1, to: b.y0, covered: false } }).collect();
        let foot = drawn.iter().find(|b| tells_foot(&drawn, b))?.from;
        let own = whose(&drawn, numbers, lying);
        let long: Vec<(f64, Printed, f64)> = drawn.iter().zip(own).filter(|(b, _)| (b.from - foot).abs() <= 3.0).filter_map(|(b, k)| Some(((b.to - foot).abs(), numbers[k?].number, b.to))).filter(|n| n.1.value > 0.0 && n.0 > 0.0).collect();
        let longest = long.iter().map(|n| n.0).fold(0.0, f64::max);
        let mut each: Vec<f64> = long.iter().filter(|n| n.0 > SAYS_NOTHING * longest).map(|n| n.0 / n.1.value).collect();
        each.sort_by(f64::total_cmp);
        let px = *each.get(each.len() / 2)?;
        let fits = |n: &&(f64, Printed, f64)| (n.0 - px * n.1.value).abs() <= (LINE * longest).max(LEAST) + px * n.1.rounding;
        let fit: Vec<_> = long.iter().filter(|n| n.0 > SAYS_NOTHING * longest).filter(fits).collect();
        if fit.len() < bars.len().clamp(2, 3) || fit.len() * 2 <= each.len() {
            return None;
        }
        let top = fit.iter().max_by(|a, b| a.0.total_cmp(&b.0))?;
        Some(BarScale { lying, foot, end: top.2, value: top.1.value })
    };
    way(false).or_else(|| way(true))
}

fn tells_foot(bars: &[DrawnBar], b: &DrawnBar) -> bool {
    bars.iter().filter(|o| (o.from - b.from).abs() <= 3.0).count() * 2 > bars.len()
}

/// On the side of the foot the bars are on: a zero on the other side is of the axis.
fn inside_plot(bars: &[DrawnBar], foot: f64, along: (f64, f64)) -> bool {
    let up = bars.iter().filter(|b| b.to > b.from).count() * 2 > bars.len();
    let c = (along.0 + along.1) / 2.0;
    if up { c > foot } else { c < foot }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Upright bars 20 px wide every 40 px on y = 200, a value of 1 to a pixel, each with this print on it. A number is
    /// 14 by 10 px and stands 3 px over its bar, or as far as said.
    fn read(bars: &[(f64, &str)], over: f64) -> Option<BarNumbers> {
        let drawn: Vec<DrawnBar> = bars.iter().enumerate().filter(|(_, b)| b.0 > 0.0).map(|(i, b)| DrawnBar { across: (40.0 * i as f64, 40.0 * i as f64 + 20.0), from: 200.0, to: 200.0 - b.0, covered: false }).collect();
        let print: Vec<NumberAt> = bars.iter().enumerate().filter_map(|(i, b)| {
            let (x, y) = (40.0 * i as f64 + 3.0, 200.0 - b.0 - over);
            NumberAt::read(b.1, IBox { x0: x, y0: y - 10.0, x1: x + 14.0, y1: y })
        }).collect();
        let upright = numbers_on_bars(&drawn, &print, false, 200.0, |_, v| 200.0 - v);
        // the same figure lying down, to the right
        let turned: Vec<DrawnBar> = drawn.iter().map(|b| DrawnBar { from: 0.0, to: b.from - b.to, ..*b }).collect();
        let aside: Vec<NumberAt> = print.iter().map(|n| (n, n.at)).map(|(n, b)| NumberAt { at: IBox { x0: 200.0 - b.y1, y0: b.x0 + 2.0, x1: 214.0 - b.y1, y1: b.x0 + 12.0 }, ..*n }).collect();
        let lying = numbers_on_bars(&turned, &aside, true, 200.0, |_, v| v);
        assert_eq!(lying.as_ref().map(|r| (&r.values, &r.wrong, r.zeros.len())), upright.as_ref().map(|r| (&r.values, &r.wrong, r.zeros.len())), "lying down");
        upright
    }

    #[test]
    fn the_number_over_a_bar_or_in_its_end_is_its_value() {
        for over in [3.0, 25.0, -14.0] {
            assert_eq!(read(&[(100.4, "100.2"), (49.0, "50"), (151.0, "150")], over).unwrap().values, [Some(100.2), Some(50.0), Some(150.0)], "{over}");
        }
    }

    #[test]
    fn a_number_that_is_not_what_is_drawn_is_wrong_and_no_value() {
        let r = read(&[(100.0, "100"), (50.0, "80"), (150.0, "150")], 3.0).unwrap();
        assert_eq!((r.values, r.wrong.len(), r.wrong[0].0), (vec![Some(100.0), None, Some(150.0)], 1, 1));
    }

    #[test]
    fn the_edge_of_a_bar_read_as_a_one_is_no_part_of_its_number() {
        assert_eq!(read(&[(91.8, "191.76"), (87.9, "87.96"), (130.0, "130")], 1.0).unwrap().values, [Some(91.76), Some(87.96), Some(130.0)]);
        assert_eq!(read(&[(91.8, "175"), (87.9, "87.96"), (130.0, "130")], 1.0).unwrap().wrong[0].1.value, 175.0, "one that fits neither way is wrong as it stands");
    }

    #[test]
    fn two_numbers_read_as_one_are_of_neither_bar() {
        let bars = [100.0, 98.0, 60.0, 40.0].iter().enumerate().map(|(i, v)| DrawnBar { across: (20.0 * i as f64, 20.0 * i as f64 + 20.0), from: 200.0, to: 200.0 - v, covered: false }).collect::<Vec<_>>();
        let at = |x0: f64, x1: f64, y: f64| IBox { x0, y0: y - 10.0, x1, y1: y };
        let print = [NumberAt::read("10098", at(2.0, 38.0, 97.0)).unwrap(), NumberAt::read("60", at(43.0, 57.0, 137.0)).unwrap(), NumberAt::read("40", at(63.0, 77.0, 157.0)).unwrap()];
        let r = numbers_on_bars(&bars, &print, false, 200.0, |_, v| 200.0 - v).unwrap();
        assert_eq!((r.values, r.wrong), (vec![None, None, Some(60.0), Some(40.0)], vec![]));
    }

    #[test]
    fn numbers_of_something_else_are_no_values() {
        assert_eq!(read(&[(100.0, "12"), (50.0, "14"), (150.0, "9")], 3.0), None, "how many were asked");
        // each bar's share of all of them: those of the three smallest could be anything
        assert_eq!(read(&[(130.0, "65.10%"), (32.0, "15.98%"), (3.0, "1.55%"), (1.0, "0.51%"), (1.0, "0.26%")], 3.0), None);
        assert_eq!(read(&[(100.0, "100"), (50.0, ""), (150.0, "")], 3.0), None, "one alone says nothing");
    }

    #[test]
    fn a_zero_printed_where_no_bar_is_stands_there() {
        assert_eq!(read(&[(100.0, "100"), (0.0, "0"), (150.0, "150")], 3.0).unwrap().zeros, [50.0]);
        assert_eq!(read(&[(100.0, "100"), (0.0, "0"), (150.0, "150")], -14.0).unwrap().zeros, [] as [f64; 0], "past the foot, it is the axis' own");
    }

    #[test]
    fn a_number_past_a_covered_bar_is_of_the_one_on_it() {
        let bars = [DrawnBar { across: (0.0, 20.0), from: 200.0, to: 100.0, covered: true }, DrawnBar { across: (0.0, 20.0), from: 100.0, to: 40.0, covered: false }];
        let at = |y: f64| IBox { x0: 3.0, y0: y - 5.0, x1: 17.0, y1: y + 5.0 };
        let print = [NumberAt::read("100", at(150.0)).unwrap(), NumberAt::read("60", at(70.0)).unwrap()];
        let r = numbers_on_bars(&bars, &print, false, 200.0, |i, v| bars[i].from - v).unwrap();
        assert_eq!(r.values, [Some(100.0), Some(60.0)]);
    }

    #[test]
    fn numbers_on_bars_are_a_scale_where_the_axis_has_none() {
        let of = |v: &[(f64, &str)]| {
            let bars: Vec<IBox> = v.iter().enumerate().map(|(i, b)| IBox { x0: 40.0 * i as f64, y0: 200.0 - b.0, x1: 40.0 * i as f64 + 20.0, y1: 200.0 }).collect();
            let print: Vec<NumberAt> = bars.iter().zip(v).filter_map(|(b, v)| NumberAt::read(v.1, IBox { x0: b.x0 + 3.0, y0: b.y0 - 13.0, x1: b.x0 + 17.0, y1: b.y0 - 3.0 })).collect();
            let turn = |b: &IBox| IBox { x0: 200.0 - b.y1, y0: b.x0, x1: 200.0 - b.y0, y1: b.x1 };
            let up = scale_of_bars(&bars, &print);
            let lying = scale_of_bars(&bars.iter().map(turn).collect::<Vec<_>>(), &print.iter().map(|n| NumberAt { at: turn(&n.at), ..*n }).collect::<Vec<_>>());
            assert_eq!(lying.map(|s| (s.lying, s.foot, s.end, s.value)), up.map(|s| (true, 0.0, 200.0 - s.end, s.value)));
            up.map(|s| (s.lying, s.foot, s.end, s.value))
        };
        assert_eq!(of(&[(100.0, "0.5"), (60.0, "0.3"), (180.0, "0.9")]), Some((false, 200.0, 20.0, 0.9)));
        assert_eq!(of(&[(100.0, "0.5"), (60.0, "0.3"), (180.0, "0.1"), (40.0, "0.2")]), Some((false, 200.0, 100.0, 0.5)), "one is wrong");
        assert_eq!(of(&[(100.0, "12"), (60.0, "14"), (180.0, "9")]), None, "they count something else");
        assert_eq!(of(&[(100.0, "50"), (60.0, "46"), (180.0, "58")]), None, "bars that do not start at zero");
    }
}
