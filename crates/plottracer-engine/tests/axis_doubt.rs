//! 3.8, docs/v3.8-axis-doubt-cases.md: an axis is read from the numbers along it, and those that do not bear its scale out are
//! said. The numbers stand along y = 300, at their ticks.
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_engine::label_calibration::{axis_doubt, AxisFromLabels, AxisRead, LabelPair, Side, UnusedMark, VetHow};

fn at(x: f64) -> IBox {
    IBox { x0: x - 8.0, y0: 300.0, x1: x + 8.0, y1: 312.0 }
}

/// The numbers used, each (its place, what is printed, its value); and those left over.
fn doubt(used: &[(f64, &str, f64)], left: &[(f64, &str)], log: bool) -> Option<String> {
    let printed = |t: &str| t.replace(',', ".").parse::<f64>().unwrap();
    axis_doubt(&AxisFromLabels {
        axis: 'x',
        outcome: Ok(AxisRead { log, side: Side::Bottom, second: None }),
        pairs: used.iter().map(|&(x, t, v)| LabelPair { value: v, label: t.into(), label_box: at(x), tick: [x, 295.0], vetted: (printed(t) != v).then(|| (t.to_string(), VetHow::Reassigned)) }).collect(),
        unused: left.iter().map(|&(x, t)| UnusedMark { label: Some(t.into()), r#box: at(x), reason: String::new() }).collect(),
        past: None,
    })
}

#[test]
fn numbers_that_all_bear_the_scale_out_are_not_doubted() {
    assert_eq!(doubt(&[(100.0, "0", 0.0), (200.0, "10", 10.0), (300.0, "20", 20.0)], &[], false), None);
    assert_eq!(doubt(&[(100.0, "0", 0.0), (300.0, "20", 20.0)], &[(201.0, "10")], false), None, "one without a tick mark bears it out too");
    assert_eq!(doubt(&[(100.0, "1", 1.0), (300.0, "100", 100.0)], &[(200.0, "10")], true), None, "and on a log axis");
    assert_eq!(doubt(&[(100.0, "0", 0.0), (300.0, "1", 1.0)], &[(200.0, "0,5")], false), None, "and with a decimal comma");
}

#[test]
fn one_misread_number_among_many_is_not_said() {
    let used = [(100.0, "0", 0.0), (200.0, "4", 1.0), (300.0, "2", 2.0), (400.0, "3", 3.0), (500.0, "4", 4.0)];
    assert_eq!(doubt(&used, &[], false), None);
}

#[test]
fn two_numbers_alone_are_said() {
    assert_eq!(doubt(&[(100.0, "0", 0.0), (300.0, "20", 20.0)], &[], false).unwrap(), "The X axis rests on two numbers only, 0 and 20. Check that both are right.");
    assert!(doubt(&[(100.0, "0", 0.0), (300.0, "20", 20.0)], &[(300.0, "20")], false).unwrap().contains("two numbers only"), "one of them read twice is no third");
}

#[test]
fn numbers_that_stand_elsewhere_are_said() {
    // "25" read as "2"
    let said = doubt(&[(300.0, "2", 2.0), (250.0, "20", 20.0)], &[(50.0, "0"), (100.0, "5"), (150.0, "10"), (350.0, "30")], false).unwrap();
    assert!(said.starts_with("Along X, 0, 5, 10 and 30 do not stand where the scale read from 2 and 20 puts them."), "{said}");
}

#[test]
fn values_at_even_spaces_that_are_no_scale_are_said() {
    let said = doubt(&[(100.0, "0", 0.0), (150.0, "0.75", 0.75), (200.0, "1.5", 1.5), (250.0, "3", 2.25)], &[(300.0, "6")], false).unwrap();
    assert!(said.starts_with("Along X, 3 and 6 do not stand where the scale read from 0, 0.75 and 1.5 puts them."), "{said}");
}

#[test]
fn an_axis_that_was_not_read_has_its_own_reason() {
    assert_eq!(axis_doubt(&AxisFromLabels { axis: 'y', outcome: Err("no".into()), pairs: vec![], unused: vec![], past: None }), None);
}
