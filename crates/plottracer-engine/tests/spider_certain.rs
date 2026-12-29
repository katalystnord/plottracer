//! When the web and the names of a figure settle that it is a spider chart, after classifiers that were unsure. The
//! numbers are those of published figures (2026-12-29).

use plottracer_engine::spider_read::{SpiderAxis, SpiderRead};

fn read(axes: usize, named: usize, web: f64, at_ends: f64) -> SpiderRead {
    let axis = |i| SpiderAxis { turn: 0.0, name: (i < named).then(|| "a name".to_string()), at: 100.0, value: None };
    SpiderRead { x: 0.0, y: 0.0, center: None, axes: (0..axes).map(axis).collect(), web, at_ends }
}

#[test]
fn a_clear_web_with_a_name_at_every_axis_is_a_spider() {
    assert!(read(11, 11, 12.6, 0.92).is_certain(0.02));
    assert!(read(28, 28, 15.4, 0.88).is_certain(0.08));
    // one name of 23 was not read
    assert!(read(23, 22, 23.8, 0.95).is_certain(0.09));
}

#[test]
fn three_or_four_arms_need_the_classifiers_too() {
    assert!(read(3, 3, 31.2, 0.94).is_certain(0.41));
    // a ternary diagram, and a heatmap with a tree
    assert!(!read(3, 3, 16.8, 0.84).is_certain(0.08));
    assert!(!read(3, 3, 18.2, 0.80).is_certain(0.0));
}

#[test]
fn names_or_a_web_alone_are_no_spider() {
    // a Venn diagram of five sets; a flower of names without a web; a heatmap's grid
    assert!(!read(5, 5, 19.7, 0.74).is_certain(0.0));
    assert!(!read(5, 5, 2.4, 0.80).is_certain(0.0));
    assert!(!read(28, 23, 30.4, 0.53).is_certain(0.02));
}
