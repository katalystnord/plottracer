//! The number a figure prints on a slice or a bar. It is what its authors meant, so where it agrees with what is drawn it
//! is the value. Authors print wrong numbers too: where it does not agree, both are said and a person decides. New in 3.8.
//! Cases: docs/v3.8-pie-cases.md, "The numbers printed on it".

/// THE LINE: this near what is drawn, as a part of full scale and beyond the number's own rounding, and it is that number.
pub const LINE: f64 = 0.01;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Printed {
    pub value: f64,
    /// Half of its last digit: "15" stands for 14.5 to 15.5, "15.0" for 14.95 to 15.05.
    pub rounding: f64,
    pub percent: bool,
}

impl Printed {
    /// A number and nothing else but a percent sign: "15", "15.0 %", "12,5", "1,200", "-3". Not "n = 12", not "15 a".
    pub fn parse(text: &str) -> Option<Printed> {
        let t = text.trim().replace(['\u{2212}', '\u{2013}'], "-");
        let (t, percent) = t.strip_suffix('%').map_or((t.as_str(), false), |t| (t.trim_end(), true));
        let digits = t.strip_prefix(['-', '+']).unwrap_or(t);
        if !digits.starts_with(|c: char| c.is_ascii_digit()) || !digits.ends_with(|c: char| c.is_ascii_digit()) || !digits.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | ' ')) {
            return None;
        }
        let mut parts: Vec<&str> = digits.split(['.', ',', ' ']).collect();
        let marks: Vec<char> = digits.chars().filter(|c| !c.is_ascii_digit()).collect();
        // thousands stand in threes behind one to three digits, and one mark parts them all
        let threes = |p: &[&str]| p.len() > 1 && (1..=3).contains(&p[0].len()) && p[0] != "0" && p[1..].iter().all(|q| q.len() == 3);
        let decimals = match marks.last() {
            None => "",
            Some('.') if marks.len() == 1 => parts.pop()?,
            Some(&m) if threes(&parts) && marks.iter().all(|&k| k == m) => "",
            Some(' ') => return None,
            Some(&m) if marks.iter().filter(|&&k| k == m).count() == 1 => parts.pop()?,
            _ => return None,
        };
        if parts.len() > 1 && !threes(&parts) {
            return None;
        }
        let value: f64 = format!("{}.{}", parts.concat(), if decimals.is_empty() { "0" } else { decimals }).parse().ok()?;
        Some(Printed { value: if t.starts_with('-') { -value } else { value }, rounding: 0.5 * 10f64.powi(-(decimals.len() as i32)), percent })
    }

    /// Whether it is the number of what measures this, on an axis or in a whole this large.
    pub fn is_of(&self, measured: f64, full_scale: f64) -> bool {
        (self.value - measured).abs() <= LINE * full_scale.abs() + self.rounding * (1.0 + 1e-9)
    }
}

/// What the numbers on the slices of a pie say.
#[derive(Debug, Clone, PartialEq)]
pub struct PieNumbers {
    /// What the whole pie stands for: 100 where they are percentages, their sum where they are counts.
    pub whole: f64,
    /// The value of each slice the numbers settle: its own, or for the last one what the others leave of the whole. None
    /// of them where a number is wrong and the others do not say what it should be.
    pub values: Vec<Option<f64>>,
    /// The slices with a number that is not what is drawn.
    pub wrong: Vec<usize>,
    /// Every slice has its percentage, none is wrong by itself, and this is what they add up to instead of 100.
    pub adds_up_to: Option<f64>,
}

/// The numbers printed on the slices, each with the share drawn, as a part of 1. None where they are not of the slices.
pub fn on_a_pie(printed: &[Option<Printed>], shares: &[f64]) -> Option<PieNumbers> {
    let n = printed.len();
    let known: Vec<Printed> = printed.iter().flatten().copied().collect();
    let sum: f64 = known.iter().map(|p| p.value).sum();
    let rounding: f64 = known.iter().map(|p| p.rounding).sum();
    let hundred = known.len() == n && (sum - 100.0).abs() <= rounding + 1e-9;
    let percent = hundred || known.iter().any(|p| p.percent);
    // counts: what they add up to is the whole. One that is wrong spoils the sum, not what the others say of it
    let whole = if percent { 100.0 } else { whole_of_counts(printed, shares)? };
    // where each person gave more than one answer the percentages add up to more, and the slices are drawn as parts of that
    let fit = |whole: f64| (0..n).all(|i| printed[i].is_some_and(|p| p.is_of(whole * shares[i], whole)));
    if percent && n > 1 && known.len() == n && !fit(100.0) && fit(sum) {
        return Some(PieNumbers { whole: sum, values: printed.iter().map(|p| p.map(|p| p.value)).collect(), wrong: Vec::new(), adds_up_to: Some(sum) });
    }
    let near = |i: usize| printed[i].filter(|p| (!percent || p.percent || hundred) && p.is_of(whole * shares[i], whole));
    let mut values: Vec<Option<f64>> = (0..n).map(|i| near(i).map(|p| p.value)).collect();
    let wrong: Vec<usize> = (0..n).filter(|&i| values[i].is_none() && printed[i].is_some_and(|p| p.percent == percent)).collect();
    // all but one are known: the last is what they leave, rounded as they are
    let open: Vec<usize> = (0..n).filter(|&i| values[i].is_none()).collect();
    if let (&[last], true, true) = (&open[..], percent, n > 2) {
        let taken = || (0..n).filter_map(near);
        let step = 2.0 * taken().map(|p| p.rounding).fold(f64::INFINITY, f64::min);
        let left = ((100.0 - values.iter().flatten().sum::<f64>()) / step).round() * step;
        if left > 0.0 && (left - 100.0 * shares[last]).abs() <= 100.0 * LINE + taken().map(|p| p.rounding).sum::<f64>() {
            values[last] = Some((left * 1e6).round() / 1e6);
        }
    }
    // never a mix of what is printed and what is drawn, which would not add up
    if wrong.iter().any(|&i| values[i].is_none()) {
        values = vec![None; n];
    }
    let adds_up_to = (percent && !hundred && wrong.is_empty() && known.len() == n && known.iter().all(|p| p.percent)).then_some(sum);
    Some(PieNumbers { whole, values, wrong, adds_up_to })
}

/// What a pie of counts stands for: all of them have to be their slices', or all but one of four or more.
fn whole_of_counts(printed: &[Option<Printed>], shares: &[f64]) -> Option<f64> {
    let all: Vec<Printed> = printed.iter().copied().collect::<Option<_>>()?;
    let of = |without: Option<usize>| {
        let kept = || (0..all.len()).filter(move |&i| Some(i) != without);
        let whole = kept().map(|i| all[i].value).sum::<f64>() / kept().map(|i| shares[i]).sum::<f64>();
        (whole > 0.0 && whole.is_finite() && kept().all(|i| all[i].is_of(whole * shares[i], whole))).then_some(whole)
    };
    if all.len() < 2 {
        return None;
    }
    let sum: f64 = all.iter().map(|p| p.value).sum();
    of(None).map(|_| sum).or_else(|| (all.len() > 3).then(|| (0..all.len()).find_map(|i| of(Some(i)))).flatten())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(t: &str) -> Option<(f64, f64)> {
        Printed::parse(t).map(|p| (p.value, p.rounding))
    }

    fn on(t: &[&str], shares: &[f64]) -> Option<PieNumbers> {
        on_a_pie(&t.iter().map(|t| Printed::parse(t)).collect::<Vec<_>>(), shares)
    }

    #[test]
    fn a_number_is_read_with_its_rounding() {
        assert_eq!(read("15"), Some((15.0, 0.5)));
        assert_eq!(read("15.0 %"), Some((15.0, 0.05)));
        assert_eq!(read("12,5"), Some((12.5, 0.05)));
        assert_eq!(read("1,200"), Some((1200.0, 0.5)));
        assert_eq!(read("1,234.5"), Some((1234.5, 0.05)));
        assert_eq!(read("0.125"), Some((0.125, 0.0005)));
        assert_eq!(read("\u{2212}3"), Some((-3.0, 0.5)));
    }

    #[test]
    fn a_sample_size_or_a_letter_is_no_value() {
        for t in ["n = 12", "a", "15 a", "**", "", "%", "1.2.3", "p < 0.05", "2019-2020"] {
            assert_eq!(read(t), None, "{t}");
        }
    }

    #[test]
    fn within_the_line_it_is_the_printed_number() {
        let p = Printed::parse("15").unwrap();
        assert!(p.is_of(14.97, 100.0) && p.is_of(13.6, 100.0) && !p.is_of(13.4, 100.0));
        assert!(!Printed::parse("72").unwrap().is_of(12.1, 100.0));
    }

    #[test]
    fn percentages_of_a_pie_are_its_values() {
        let n = on(&["12%", "33%", "40%", "15%"], &[0.1204, 0.3296, 0.4004, 0.1497]).unwrap();
        assert_eq!((n.whole, n.values), (100.0, vec![Some(12.0), Some(33.0), Some(40.0), Some(15.0)]));
    }

    #[test]
    fn the_last_slice_is_what_the_others_leave() {
        let drawn = [0.1204, 0.3296, 0.4004, 0.1497];
        for last in ["72%", "", "n = 4"] {
            assert_eq!(on(&[last, "33%", "40%", "15%"], &drawn).unwrap().values[0], Some(12.0), "{last}");
        }
        assert_eq!(on(&["", "33.1%", "39.8%", "15.0%"], &drawn).unwrap().values[0], Some(12.1), "as finely as they are printed");
        // two are open: what is left cannot be shared out
        assert_eq!(on(&["72%", "", "40%", "15%"], &drawn).unwrap().values, [None; 4]);
        // what is left is not what is drawn: one of the others is wrong too
        assert_eq!(on(&["", "33%", "40%", "15%"], &[0.2, 0.33, 0.4, 0.15]).unwrap().values[0], None);
    }

    #[test]
    fn a_wrong_number_is_said_and_not_taken() {
        let drawn = [0.1204, 0.3296, 0.4004, 0.1497];
        // the authors' mistake or the reader's: what the others leave is the value, and it is said
        let n = on(&["72%", "33%", "40%", "15%"], &drawn).unwrap();
        assert_eq!((n.values[0], n.wrong, n.adds_up_to), (Some(12.0), vec![0], None));
        // two that changed places add up to 100 all the same
        let n = on(&["15%", "33%", "40%", "12%"], &drawn).unwrap();
        assert_eq!((n.values, n.wrong, n.adds_up_to), (vec![None; 4], vec![0, 3], None));
        // no single one is off by more than the line, and still they do not add up
        assert_eq!(on(&["13%", "34%", "41%", "16%"], &drawn).unwrap().adds_up_to, Some(104.0));
        // a label that was not read is no mistake
        assert!(on(&["", "33%", "40%", "15%"], &drawn).unwrap().wrong.is_empty());
        let n = on(&["120", "330", "400", "510"], &drawn).unwrap();
        assert_eq!((n.values[3], n.wrong), (None, vec![3]));
        assert!((n.whole - 1000.0).abs() < 5.0, "{}", n.whole);
    }

    #[test]
    fn a_pie_drawn_wrong_is_not_read_half_from_its_numbers() {
        // "Number of Students": the numbers add up, and are not what is drawn
        let n = on(&["16%", "30%", "10%", "20%", "24%"], &[0.1708, 0.3768, 0.0617, 0.1391, 0.2517]).unwrap();
        assert_eq!((n.values, n.wrong, n.adds_up_to), (vec![None; 5], vec![1, 2, 3], None));
    }

    #[test]
    fn percentages_of_people_who_gave_three_answers_are_parts_of_their_sum() {
        // "What are your three most favorite types of pie?"
        let all = [47.0, 37.0, 32.0, 27.0, 25.0, 24.0, 24.0, 21.0, 18.0, 16.0];
        let (text, shares): (Vec<String>, Vec<f64>) = all.iter().map(|v| (format!("{v}%"), v / 271.0)).unzip();
        let n = on(&text.iter().map(String::as_str).collect::<Vec<_>>(), &shares).unwrap();
        assert_eq!((n.whole, n.values, n.wrong, n.adds_up_to), (271.0, all.map(Some).to_vec(), vec![], Some(271.0)));
    }

    #[test]
    fn rounded_shares_stay_as_they_are_printed() {
        let n = on(&["33%", "33%", "33%"], &[1.0 / 3.0; 3]).unwrap();
        assert_eq!((n.values, n.adds_up_to), (vec![Some(33.0); 3], None));
    }

    #[test]
    fn counts_add_up_to_what_the_whole_pie_stands_for() {
        let n = on(&["120", "330", "400", "150"], &[0.1204, 0.3296, 0.4004, 0.1497]).unwrap();
        assert_eq!((n.whole, n.values), (1000.0, vec![Some(120.0), Some(330.0), Some(400.0), Some(150.0)]));
        assert_eq!(on(&["1", "2", "3", "4"], &[0.4, 0.3, 0.2, 0.1]), None, "numbers that name the slices");
        assert_eq!(on(&["120", "330", "", "150"], &[0.12, 0.33, 0.4, 0.15]), None, "one is missing: the whole is not known");
    }
}
