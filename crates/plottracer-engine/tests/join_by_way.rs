//! 3.8, docs/v3.8-broken-line-cases.md: two pieces joined by the way their ink was followed.
use plottracer_engine::line_edits::{join_by_way, LinePoint};

#[test]
fn the_way_between_two_pieces_is_measured_points() {
    let line = |x: &[f64]| x.iter().map(|&x| LinePoint { x, y: 0.0, role: None, meta: None }).collect::<Vec<_>>();
    let way: Vec<[f64; 2]> = (11..20).map(|x| [f64::from(x), f64::from(10 - (x - 15i32).abs())]).collect();
    // given the other way round, and one of them from its right end
    let got = join_by_way(&line(&[20.0, 25.0, 30.0]), &line(&[10.0, 5.0, 0.0]), &way);
    assert!(got.windows(2).all(|p| p[0].x < p[1].x), "left to right: {got:?}");
    assert_eq!((got[0].x, got[got.len() - 1].x), (0.0, 30.0));
    assert!(got.iter().all(|p| p.role.is_none()), "none is bridged");
    assert!(got.iter().any(|p| p.y > 8.0), "by the way that was given: {got:?}");
}
