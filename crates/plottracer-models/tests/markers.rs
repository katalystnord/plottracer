//! The marker model the app ships, on markers drawn here.

use plottracer_models::reader::{About, ModelDirs, Reader};
use plottracer_models::{Models, Picture};

const W: usize = 400;
const H: usize = 300;

#[test]
fn full_circles_and_open_squares_are_seen_on_their_lines_and_told_apart() {
    let mut px = vec![255u8; W * H * 4];
    let mut black = |x: usize, y: usize, v: u8| px[(y * W + x) * 4..][..3].fill(v);
    let marks: Vec<(usize, usize, bool)> = (0..6).flat_map(|k| [(50 + 60 * k, 80 + 10 * k, false), (50 + 60 * k, 230 - 10 * k, true)]).collect();
    for x in 50..350 {
        for t in 0..2 {
            black(x, 80 + (x - 50) / 6 + t, 0);
            black(x, 230 - (x - 50) / 6 + t, 0);
        }
    }
    for &(x, y, square) in &marks {
        for (dy, dx) in (0..13usize).flat_map(|a| (0..13usize).map(move |b| (a, b))) {
            let (a, b) = (dy as f64 - 6.0, dx as f64 - 6.0);
            let inner = a.abs().max(b.abs()) < 4.5;
            if square || a.hypot(b) <= 6.2 {
                black(x + dx - 6, y + dy - 6, if square && inner { 255 } else { 0 });
            }
        }
    }
    let models = Models::new(ModelDirs::under(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models")), None);
    let seen = models.ask(About::Axes, move |r: &mut Reader, stop: &_| r.see_markers(&Picture::new(&px, W, H).unwrap(), stop), || {}).wait().unwrap();
    for (x, y, square) in marks {
        let near = seen.iter().find(|m| (m.x - x as f64).hypot(m.y - y as f64) < 2.5).unwrap_or_else(|| panic!("nothing at {x},{y}: {seen:?}"));
        assert!(near.score > 0.5 && near.shape[square as usize] > 0.5 && near.fill[square as usize] > 0.5, "{near:?}, square: {square}");
    }
    assert_eq!(seen.iter().filter(|m| m.score > 0.3).count(), 12, "{seen:?}");
}
