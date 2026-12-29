//! An axis whose numbers leave out a stretch. Cases: docs/v3.6-broken-axes-cases.md.
use plottracer_core::algorithms::find_lines::from_drawing::PlacedDrawing;
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_engine::axis_detection::break_points;
use plottracer_engine::drawing_placement::PlacedText;
use plottracer_engine::label_calibration::{read_axes_from_labels, AxisFromLabels};
use plottracer_engine::picture_axes::label_ticks;

/// The Y axis read from numbers printed at these heights, each the middle of its own tick as on a picture.
fn read(at: &[(f64, &str)]) -> AxisFromLabels {
    let texts: Vec<_> = at.iter().map(|&(y, s)| PlacedText { str: s.into(), r#box: IBox { x0: 60.0, y0: y - 7.0, x1: 95.0, y1: y + 7.0 }, size: 14.0, confidence: Some(95.0), alternatives: None }).collect();
    let dets = vec![plottracer_engine::picture_axes::Detection { cls: "plot_area".into(), r#box: IBox { x0: 108.0, y0: 40.0, x1: 870.0, y1: 644.0 }, score: 0.9 }];
    let shapes = label_ticks(&texts, &dets, 1.4);
    let d = PlacedDrawing { shapes, text: Vec::new(), px_per_pt: 1.4 };
    read_axes_from_labels(&d, &texts, 900.0, 700.0).y
}

#[test]
fn numbers_on_two_scales_are_a_broken_axis() {
    let y = read(&[(644.0, "0"), (529.3, "10"), (414.5, "20"), (299.8, "30"), (285.5, "200"), (170.7, "250"), (56.0, "300")]);
    assert_eq!(y.pairs.iter().map(|p| p.value).collect::<Vec<_>>(), [0.0, 10.0, 20.0, 30.0]);
    let ((_, at), [a, b]) = break_points(&y).expect("a break");
    assert!((at - 292.65).abs() < 0.5, "{at}");
    assert_eq!((a.2, b.2), (200.0, 300.0));
    assert!((a.1 - 285.5).abs() < 0.5 && (b.1 - 56.0).abs() < 0.5);
}

#[test]
fn the_same_step_on_both_sides_is_a_broken_axis_too() {
    let y = read(&[(600.0, "0"), (500.0, "10"), (400.0, "20"), (300.0, "70"), (200.0, "80"), (100.0, "90")]);
    assert_eq!(break_points(&y).expect("a break").1[0].2, 70.0);
}

#[test]
fn one_misread_number_is_no_break() {
    for at in [
        // 50 misread, last and in the middle; 40 misread low
        vec![(600.0, "0"), (500.0, "10"), (400.0, "20"), (300.0, "30"), (200.0, "40"), (100.0, "500")],
        vec![(600.0, "0"), (500.0, "10"), (400.0, "20"), (300.0, "80"), (200.0, "40"), (100.0, "50")],
        vec![(600.0, "0"), (500.0, "10"), (400.0, "20"), (300.0, "30"), (200.0, "45"), (100.0, "50")],
        // and a plain axis, and one of powers
        vec![(600.0, "0"), (500.0, "10"), (400.0, "20"), (300.0, "30"), (200.0, "40"), (100.0, "50")],
        vec![(600.0, "1"), (500.0, "10"), (400.0, "100"), (300.0, "1000"), (200.0, "10000")],
    ] {
        let y = read(&at);
        assert!(y.ok() && y.past.is_none(), "{at:?}: {y:?}");
    }
}
