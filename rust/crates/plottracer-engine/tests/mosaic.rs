//! Tiles put in columns or rows, and the names printed along them. Cases in docs/v3.3-mosaic-cases.md.

use plottracer_engine::mosaic::{arrange, strip_names, Tile, Word};

/// Columns 0-30, 30-80 and 80-100, each cut in two at its own height, on a picture of ten pixels to the unit.
fn tiles(lying: bool) -> Vec<Tile> {
    let mut out = Vec::new();
    for (c, (a, b, cut)) in [(0.0, 30.0, 40.0), (30.0, 80.0, 25.0), (80.0, 100.0, 90.0)].into_iter().enumerate() {
        for (series, (lo, hi)) in [(0.0, cut), (cut, 100.0)].into_iter().enumerate() {
            let along = (a * 10.0, b * 10.0);
            let up = (1000.0 - hi * 10.0, 1000.0 - lo * 10.0);
            let px = if lying { [up.0, along.0, up.1, along.1] } else { [along.0, up.0, along.1, up.1] };
            let (x, y) = if lying { ((lo, hi), (a, b)) } else { ((a, b), (lo, hi)) };
            out.push(Tile { series, tuple: c, px, x, y, name: None });
        }
    }
    out.reverse();
    out
}

#[test]
fn the_tiles_stand_in_the_columns_they_line_up_in_or_in_rows() {
    for lying in [false, true] {
        let m = arrange(&tiles(lying));
        assert_eq!((m.lying, m.strips.len(), m.noun()), (lying, 3, if lying { "Row" } else { "Column" }));
        assert_eq!(m.strips.iter().map(|s| s.extent(lying)).collect::<Vec<_>>(), [(0.0, 30.0), (30.0, 80.0), (80.0, 100.0)]);
        assert!(m.strips.iter().all(|s| s.tiles.iter().map(|t| t.series).eq([0, 1])));
    }
    assert_eq!(arrange(&[]).strips.len(), 0);
}

#[test]
fn a_tile_dragged_by_a_hand_that_shakes_is_in_its_column_still() {
    let mut t = tiles(false);
    t[0].px[0] += 9.0;
    t[3].px[2] -= 12.0;
    assert_eq!(arrange(&t).strips.iter().map(|s| s.tiles.len()).collect::<Vec<_>>(), [2, 2, 2]);
}

fn word(t: &str, x: f64, y: f64) -> Word {
    (t.into(), [x - 5.0 * t.len() as f64, y - 10.0, x + 5.0 * t.len() as f64, y + 10.0])
}

#[test]
fn the_names_over_the_columns_are_taken_and_the_axis_under_them_is_not() {
    let m = arrange(&tiles(false));
    let under: Vec<Word> = (0..=5).map(|k| word(&(k * 20).to_string(), 200.0 * f64::from(k), 1020.0)).collect();
    let over = [word("Sales by region", 500.0, -60.0), word("North", 100.0, -15.0), word("America", 200.0, -15.0), word("Asia", 550.0, -15.0)];
    let got = strip_names(&m, [&under, &over]);
    assert_eq!(got, [Some("North America".to_string()), Some("Asia".into()), None]);
    assert_eq!(strip_names(&m, [&under, &[]]), [None, None, None]);
}
