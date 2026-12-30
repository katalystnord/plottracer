//! What is printed on a pie chart, given to its slices: a name beside a slice or on it, and the percentage. New in 3.8.
//! Cases: docs/v3.8-pie-cases.md.

use crate::legend_read::{lines_of, OcrWord, TextLine};
use crate::printed_value::Printed;
use plottracer_core::algorithms::pie_read::PieRead;
use std::f64::consts::TAU;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SliceText {
    pub name: Option<String>,
    /// The numbers printed on it or beside it. With more than one percentage it may be two slices of one color.
    pub numbers: Vec<Printed>,
}

impl SliceText {
    /// Its number: the percentage, where it has one. None where it has more than one, as either could be another's.
    pub fn number(&self) -> Option<Printed> {
        let percents: Vec<&Printed> = self.numbers.iter().filter(|p| p.percent).collect();
        match (&percents[..], &self.numbers[..]) {
            ([p], _) => Some(**p),
            ([], [p]) => Some(*p),
            _ => None,
        }
    }

    pub fn percents(&self) -> usize {
        self.numbers.iter().filter(|p| p.percent).count()
    }
}

/// A name is printed this far from the outline at most, as a share of the radius.
const FAR: f64 = 0.9;
/// And it lies at most this far beside the directions its slice spans, in radians.
const NEXT_TO: f64 = 0.15;

/// The name and the number in a line of text: "Clay", "33%", "Clay 33%", "Clay (33 %)", "41".
pub fn name_and_number(text: &str) -> (Option<String>, Option<Printed>) {
    let Some(sign) = text.find('%') else {
        let named = text.chars().any(char::is_alphabetic);
        return (named.then(|| text.trim().trim_end_matches([',', ';', ':']).trim_end().to_string()), Printed::parse(text));
    };
    let before = text[..sign].trim_end();
    let digits = before.char_indices().rev().take_while(|(_, c)| c.is_ascii_digit() || matches!(c, '.' | ',')).last().map(|(i, _)| i);
    let percent = digits.and_then(|i| Printed::parse(&format!("{}%", &before[i..])));
    let rest = format!("{}{}", &before[..digits.unwrap_or(before.len())], &text[sign + 1..]);
    let name = rest.trim_matches(|c: char| !c.is_alphanumeric()).to_string();
    (name.chars().any(char::is_alphabetic).then_some(name), percent)
}

/// A line under another, set as one name.
fn goes_on(a: &TextLine, b: &TextLine) -> bool {
    let gap = b.r#box.y0 - a.r#box.y1;
    let shared = a.r#box.x1.min(b.r#box.x1) - a.r#box.x0.max(b.r#box.x0);
    gap.abs() <= 0.6 * a.size.min(b.size) && shared > 0.3 * (a.r#box.x1 - a.r#box.x0).min(b.r#box.x1 - b.r#box.x0)
}

/// What is printed for each slice. A slice takes what is printed on it, and the name nearest its outline in the directions
/// it spans; a title stands farther out than the names.
pub fn slice_texts(pie: &PieRead, words: &[OcrWord]) -> Vec<SliceText> {
    let mut out = vec![SliceText::default(); pie.slices.len()];
    let lines = lines_of(words.iter().map(|w| TextLine { text: w.text.clone(), r#box: w.bbox, size: w.bbox.y1 - w.bbox.y0 }).collect());
    // each slice's numbers, with the line each is in
    let mut numbers: Vec<Vec<(Printed, usize)>> = vec![Vec::new(); pie.slices.len()];
    // the names wanted: how far out, which slice, how far from its middle, the name
    let mut names: Vec<(f64, usize, String, usize)> = Vec::new();
    for (l, line) in lines.iter().enumerate() {
        let b = line.r#box;
        let on = (b.x0 + b.x1) / 2.0;
        let up = (b.y0 + b.y1) / 2.0;
        let inside = pie.place_of(on, up).1 < 1.0;
        // beside the pie a name is told by its nearest corner, on it by its middle
        let (x, y) = if inside { (on, up) } else { (pie.x.clamp(b.x0, b.x1), pie.y.clamp(b.y0, b.y1)) };
        let (turn, out_at) = pie.place_of(x, y);
        let away = (out_at - 1.0).max(0.0);
        if away > FAR {
            continue;
        }
        let Some(s) = pie.slices.iter().position(|s| (turn - s.from).rem_euclid(TAU) < s.to - s.from) else { continue };
        let (name, number) = name_and_number(&line.text);
        numbers[s].extend(number.map(|p| (p, l)));
        if let Some(n) = name {
            names.push((if inside { 0.0 } else { away }, s, n, l));
        }
    }
    // a name beside a narrow slice can lie in the next one's directions: where that has two, the nearer goes to the slice
    // that has none
    let spare = |names: &[(f64, usize, String, usize)], k: usize| names.iter().any(|o| o.1 == names[k].1 && o.3 != names[k].3 && !goes_on(&lines[o.3], &lines[names[k].3]) && !goes_on(&lines[names[k].3], &lines[o.3]));
    for (s, slice) in pie.slices.iter().enumerate() {
        if names.iter().any(|n| n.1 == s) {
            continue;
        }
        let half = (slice.to - slice.from) / 2.0;
        let off = |l: usize| {
            let b = lines[l].r#box;
            let turn = pie.place_of((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0).0 - slice.from - half;
            ((turn + TAU / 2.0).rem_euclid(TAU) - TAU / 2.0).abs()
        };
        if let Some(k) = (0..names.len()).filter(|&k| names[k].0 > 0.0 && off(names[k].3) <= half + NEXT_TO && spare(&names, k)).min_by(|&a, &b| off(names[a].3).total_cmp(&off(names[b].3))) {
            names[k].1 = s;
        }
    }
    to_their_slices(pie, &mut numbers, &mut names, &lines);
    // the name printed with a slice's number is its name, before any that is nearer
    let with = |s: usize, l: usize| {
        let beside = |n: &&(f64, usize, String, usize)| n.1 == s && (goes_on(&lines[n.3], &lines[l]) || goes_on(&lines[l], &lines[n.3]));
        let off = |n: &&(f64, usize, String, usize)| (lines[n.3].r#box.y0 - lines[l].r#box.y0).abs();
        names.iter().find(|n| n.3 == l && n.1 == s).or_else(|| names.iter().filter(beside).min_by(|a, b| off(a).total_cmp(&off(b)))).map(|n| n.3)
    };
    let mut taken = vec![None; out.len()];
    for (s, all) in numbers.iter().enumerate() {
        out[s].numbers = all.iter().map(|n| n.0).collect();
        if let [(_, l)] = &all[..] {
            taken[s] = with(s, *l).map(|l| (0.0, l));
        }
    }
    let mut by_distance: Vec<&(f64, usize, String, usize)> = names.iter().collect();
    by_distance.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (away, s, _, l) in by_distance {
        taken[*s].get_or_insert((*away, *l));
    }
    let mut outs: Vec<f64> = taken.iter().flatten().map(|t| t.0).filter(|a| *a > 0.0).collect();
    outs.sort_by(f64::total_cmp);
    let usual = outs.get(outs.len() / 2).copied().unwrap_or(0.0);
    for (s, t) in taken.iter().enumerate() {
        let Some((away, l)) = *t else { continue };
        if away > 2.0 * usual + 0.15 {
            continue;
        }
        // the lines above and below it that belong to the same name, top to bottom
        let of = |l: usize| names.iter().find(|n| n.3 == l && n.1 == s);
        let mut whole = vec![l];
        while let Some(n) = names.iter().find(|n| n.1 == s && !whole.contains(&n.3) && whole.iter().any(|&w| goes_on(&lines[w], &lines[n.3]) || goes_on(&lines[n.3], &lines[w]))) {
            whole.push(n.3);
        }
        whole.sort_by(|a, b| lines[*a].r#box.y0.total_cmp(&lines[*b].r#box.y0));
        out[s].name = Some(whole.into_iter().filter_map(|l| of(l).map(|n| n.2.clone())).collect::<Vec<_>>().join(" "));
    }
    out
}

/// Which slice each number is of, where its place does not say. One wider than its slice has its middle over the next: it
/// goes, with its name, to the slice beside it that has none and whose share it is. Of several percentages on a slice, the
/// one that is its share is its own; the others are of something else, such as a group of slices or a bar beside the pie.
fn to_their_slices(pie: &PieRead, numbers: &mut [Vec<(Printed, usize)>], names: &mut [(f64, usize, String, usize)], lines: &[TextLine]) {
    let n = numbers.len();
    let is_of = |p: &Printed, s: usize| p.percent && p.is_of(100.0 * (pie.slices[s].to - pie.slices[s].from) / pie.sweep, 100.0);
    for s in 0..n {
        for k in (0..numbers[s].len()).rev() {
            let (p, l) = numbers[s][k];
            let own_too = numbers[s].iter().enumerate().any(|(j, q)| j != k && is_of(&q.0, s));
            let next = [(s + 1) % n, (s + n - 1) % n].into_iter().find(|&t| t != s && numbers[t].is_empty() && is_of(&p, t));
            if let Some(t) = next.filter(|_| !is_of(&p, s) || own_too) {
                let kept: Vec<usize> = numbers[s].iter().map(|n| n.1).filter(|&o| o != l).collect();
                numbers[s].remove(k);
                numbers[t].push((p, l));
                names.iter_mut().filter(|n| n.1 == s && (n.3 == l || (!kept.contains(&n.3) && goes_on(&lines[n.3], &lines[l])))).for_each(|n| n.1 = t);
            }
        }
        let own: Vec<(Printed, usize)> = numbers[s].iter().filter(|q| is_of(&q.0, s)).copied().collect();
        if let ([one], true) = (&own[..], numbers[s].iter().filter(|q| q.0.percent).count() > 1) {
            numbers[s] = vec![*one];
        }
    }
}

/// The legend's name for each slice, by its color; each name once, the closest colors first.
pub fn names_by_color(pie: &PieRead, entries: &[(String, Option<[f64; 3]>)]) -> Vec<Option<String>> {
    let far = |a: [f64; 3], b: [f64; 3]| (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt();
    let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
    for (s, slice) in pie.slices.iter().enumerate() {
        pairs.extend(entries.iter().enumerate().filter_map(|(e, (_, c))| Some((far(slice.color, (*c)?), s, e))).filter(|p| p.0 <= crate::auto_extract::SAME_INK));
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut out, mut used) = (vec![None; pie.slices.len()], vec![false; entries.len()]);
    for (_, s, e) in pairs {
        if out[s].is_none() && !used[e] {
            out[s] = Some(entries[e].0.clone());
            used[e] = true;
        }
    }
    // the one slice and the one name left are each other's: a sample nearly as light as the paper shows no color
    let (left, over): (Vec<usize>, Vec<usize>) = ((0..out.len()).filter(|&s| out[s].is_none()).collect(), (0..entries.len()).filter(|&e| !used[e]).collect());
    if let (&[s], &[e]) = (&left[..], &over[..]) {
        out[s] = Some(entries[e].0.clone());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use plottracer_core::algorithms::find_lines::ink::Box as IBox;
    use plottracer_core::algorithms::pie_read::PieSlice;

    fn pie() -> PieRead {
        // from twelve o'clock: a half, a quarter, a quarter
        let at = |t: f64| (t - 0.25) * TAU;
        let slice = |a: f64, b: f64, c: f64| PieSlice { from: at(a), to: at(b), rim: [(0.0, 0.0); 2], color: [c, 0.0, 0.0], pulled_out: 0.0 };
        PieRead { x: 200.0, y: 200.0, r: 100.0, b: 100.0, tip: (200.0, 200.0), sweep: TAU, slices: vec![slice(0.0, 0.5, 0.0), slice(0.5, 0.75, 100.0), slice(0.75, 1.0, 200.0)] }
    }

    fn word(text: &str, x: f64, y: f64) -> OcrWord {
        OcrWord { text: text.into(), bbox: IBox { x0: x, y0: y, x1: x + 8.0 * text.len() as f64, y1: y + 12.0 } }
    }

    #[test]
    fn names_beside_the_slices_and_percentages_on_them() {
        let words = [word("Soils", 180.0, 20.0), word("Clay", 310.0, 190.0), word("50%", 240.0, 195.0), word("Fine", 60.0, 280.0), word("silt", 62.0, 294.0), word("25%", 150.0, 240.0), word("Sand", 80.0, 120.0)];
        let got = slice_texts(&pie(), &words);
        assert_eq!(got.iter().map(|t| t.name.as_deref()).collect::<Vec<_>>(), [Some("Clay"), Some("Fine silt"), Some("Sand")]);
        assert_eq!(got.iter().map(|t| t.number().map(|p| p.value)).collect::<Vec<_>>(), [Some(50.0), Some(25.0), None]);
    }

    #[test]
    fn a_name_whose_corner_reaches_into_the_next_slice_names_its_own() {
        let mut p = pie();
        // 8 of a hundred, 4, and the rest, from three o'clock on
        for (s, (a, b)) in p.slices.iter_mut().zip([(0.0, 0.08), (0.08, 0.12), (0.12, 1.0)]) {
            (s.from, s.to) = (a * TAU, b * TAU);
        }
        let got = slice_texts(&p, &[word("Biomass", 312.0, 218.0), word("Solar", 292.0, 246.0), word("Wind", 60.0, 280.0)]);
        assert_eq!(got.iter().map(|t| t.name.as_deref()).collect::<Vec<_>>(), [Some("Biomass"), Some("Solar"), Some("Wind")]);
    }

    #[test]
    fn of_several_numbers_the_one_that_is_its_share_names_the_slice() {
        // "College Graduate Profile": a group's share over the middle, and a bar beside the pie with its own
        let words = [word("First-Time", 190.0, 188.0), word("Group,", 205.0, 202.0), word("74%", 256.0, 202.0), word("Bachelor's", 225.0, 240.0), word("Degree,", 225.0, 254.0), word("50%", 284.0, 254.0), word("BA,", 330.0, 190.0), word("15%", 356.0, 190.0), word("Certificate,", 60.0, 280.0), word("25%", 80.0, 294.0)];
        let got = slice_texts(&pie(), &words);
        assert_eq!(got[0].name.as_deref(), Some("Bachelor's Degree"));
        assert_eq!((got[0].percents(), got[0].number().map(|p| p.value)), (1, Some(50.0)));
        assert_eq!((got[1].name.as_deref(), got[1].number().map(|p| p.value)), (Some("Certificate"), Some(25.0)));
    }

    #[test]
    fn a_number_wider_than_its_slice_goes_to_it() {
        let mut p = pie();
        // a half, 48 of a hundred, and 2 at the top
        (p.slices[1].to, p.slices[2].from) = (p.slices[0].to + 0.48 * TAU, p.slices[0].to + 0.48 * TAU);
        let got = slice_texts(&p, &[word("50%", 240.0, 195.0), word("2%", 202.0, 120.0), word("48%", 120.0, 195.0)]);
        assert_eq!(got.iter().map(|t| (t.percents(), t.number().map(|p| p.value))).collect::<Vec<_>>(), [(1, Some(50.0)), (1, Some(48.0)), (1, Some(2.0))]);
    }

    #[test]
    fn a_name_and_a_percentage_in_one_line() {
        let parts = |t: &str| { let (n, p) = name_and_number(t); (n, p.map(|p| p.value)) };
        assert_eq!(parts("Clay 33.5%"), (Some("Clay".into()), Some(33.5)));
        assert_eq!(parts("Clay (7 %)"), (Some("Clay".into()), Some(7.0)));
        assert_eq!(parts("12 %"), (None, Some(12.0)));
        assert_eq!(parts("41"), (None, Some(41.0)));
        assert_eq!(parts("Site 3"), (Some("Site 3".into()), None));
    }

    #[test]
    fn a_legends_names_go_by_color() {
        let of = |n: &str, c: Option<[f64; 3]>| (n.to_string(), c);
        let entries = [of("C", Some([205.0, 0.0, 0.0])), of("A", Some([3.0, 0.0, 0.0])), of("X", Some([0.0, 250.0, 0.0])), of("Y", None)];
        assert_eq!(names_by_color(&pie(), &entries), [Some("A".to_string()), None, Some("C".to_string())]);
        let left = names_by_color(&pie(), &[entries[0].clone(), entries[1].clone(), entries[3].clone()]);
        assert_eq!(left[1].as_deref(), Some("Y"), "the one left over");
    }
}
