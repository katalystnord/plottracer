//! The shapes of an Area figure: the inside by even-odd, the outline of a filled region, GeoJSON. Cases in
//! docs/v3.3-area-cases.md.

use plottracer_core::algorithms::geometry::Point2D;
use plottracer_engine::shapes::*;

fn ring(p: &[(f64, f64)]) -> Vec<Point2D> {
    p.iter().map(|&(x, y)| Point2D { x, y }).collect()
}

fn square(x: f64, y: f64, side: f64) -> Vec<Point2D> {
    ring(&[(x, y), (x + side, y), (x + side, y + side), (x, y + side)])
}

fn area(rings: &[Vec<Point2D>]) -> f64 {
    measure(ShapeKind::Area, rings).unwrap().area.unwrap()
}

#[test]
fn a_ring_inside_is_taken_off_and_one_beside_is_added() {
    let lake = square(10.0, 10.0, 20.0);
    assert_eq!(area(&[square(0.0, 0.0, 100.0)]), 10000.0);
    assert_eq!(area(&[square(0.0, 0.0, 100.0), lake.clone()]), 9600.0);
    let turned: Vec<Point2D> = lake.iter().rev().copied().collect();
    assert_eq!(area(&[square(0.0, 0.0, 100.0), turned]), 9600.0, "whichever way round it was clicked");
    assert_eq!(area(&[square(0.0, 0.0, 100.0), lake, square(15.0, 15.0, 5.0)]), 9625.0, "an island in the lake");
    assert_eq!(area(&[square(0.0, 0.0, 100.0), square(200.0, 0.0, 10.0)]), 10100.0);
}

#[test]
fn an_outline_that_crosses_itself_counts_what_is_shaded() {
    // a bow tie: two triangles of 25 each, where the shoelace formula says nothing at all
    assert!((area(&[ring(&[(0.0, 0.0), (10.0, 10.0), (10.0, 0.0), (0.0, 10.0)])]) - 50.0).abs() < 1e-9);
}

#[test]
fn slanted_and_hollow_outlines_have_the_area_of_the_shoelace() {
    let r = ring(&[(0.0, 0.0), (7.0, 3.0), (12.0, -2.0), (9.0, 8.0), (3.0, 5.0), (-4.0, 9.0)]);
    let shoelace: f64 = (0..r.len()).map(|i| { let (a, b) = (r[i], r[(i + 1) % r.len()]); a.x * b.y - b.x * a.y }).sum::<f64>().abs() / 2.0;
    assert!((area(&[r]) - shoelace).abs() < 1e-9);
}

#[test]
fn a_line_has_its_length_and_an_area_its_outline_closed() {
    let l = [ring(&[(0.0, 0.0), (3.0, 4.0), (3.0, 10.0)])];
    assert_eq!(measure(ShapeKind::Line, &l), Some(ShapeMeasure { kind: ShapeKind::Line, length: 11.0, area: None }));
    assert_eq!(measure(ShapeKind::Area, &[square(0.0, 0.0, 5.0)]).unwrap().length, 20.0);
    assert_eq!(measure(ShapeKind::Points, &l), None);
    assert_eq!(measure(ShapeKind::Area, &[ring(&[(0.0, 0.0), (1.0, 1.0)])]), None, "two points enclose nothing");
}

fn mask(rows: &[&str]) -> (Vec<u8>, usize, usize) {
    (rows.iter().flat_map(|r| r.bytes().map(|b| u8::from(b == b'#'))).collect(), rows[0].len(), rows.len())
}

#[test]
fn the_outline_goes_round_the_outside_and_leaves_no_hole_for_a_printed_name() {
    let (m, w, h) = mask(&["........", ".######.", ".#.#..#.", ".######.", "........"]);
    let o = outline_of(&m, w, h, 0.0);
    assert!(o.iter().all(|p| p.x <= 1.5 || p.x >= 6.5 || p.y <= 1.5 || p.y >= 3.5), "{o:?}");
    let a = area(&[o]);
    assert!((a - 18.0).abs() <= 1.0, "{a}: six by three pixels");
}

#[test]
fn a_disc_s_outline_has_the_disc_s_area_with_few_vertices() {
    let (w, h, r) = (220usize, 220usize, 90.0f64);
    let m: Vec<u8> = (0..w * h).map(|i| u8::from(((i % w) as f64 + 0.5 - 110.0).hypot((i / w) as f64 + 0.5 - 110.0) < r)).collect();
    let o = outline_of(&m, w, h, 0.75);
    let want = std::f64::consts::PI * r * r;
    assert!((area(&[o.clone()]) / want - 1.0).abs() < 0.01, "{} of {want}", area(&[o.clone()]));
    assert!(o.len() < 80, "{}", o.len());
}

#[test]
fn a_region_one_pixel_wide_and_one_at_the_picture_s_edge_have_an_outline() {
    for rows in [&["#"][..], &["##", "##"], &["#..", "###", "..#"], &["#.#", "###"]] {
        let (m, w, h) = mask(rows);
        assert!(outline_of(&m, w, h, 0.0).len() >= 4, "{rows:?}");
    }
    assert!(outline_of(&[0, 0], 2, 1, 0.0).is_empty());
}

#[test]
fn geojson_has_holes_turned_the_other_way_and_islands_as_polygons_of_their_own() {
    let at = |r: Vec<Point2D>| r.into_iter().map(|p| (p.x, p.y)).collect::<Vec<_>>();
    let land = NamedShape { name: "Land".into(), kind: ShapeKind::Area, rings: vec![at(square(0.0, 0.0, 100.0)), at(square(10.0, 10.0, 20.0)), at(square(15.0, 15.0, 5.0)), at(square(200.0, 0.0, 10.0))] };
    let river = NamedShape { name: "River".into(), kind: ShapeKind::Line, rings: vec![vec![(0.0, 0.0), (5.0, 5.0)]] };
    let sites = NamedShape { name: "Sites".into(), kind: ShapeKind::Points, rings: vec![vec![(1.0, 2.0), (3.0, 4.0)]] };
    let text = plottracer_engine::csv_export::stringify_pretty(&geojson(&[land, river, sites], Some("km")));
    let j: serde_json::Value = serde_json::from_str(&text).unwrap();
    let f = &j["features"];
    assert_eq!((&f[0]["geometry"]["type"], &f[1]["geometry"]["type"], &f[2]["geometry"]["type"]), (&"MultiPolygon".into(), &"LineString".into(), &"MultiPoint".into()));
    assert_eq!(f[0]["properties"], serde_json::json!({ "name": "Land", "units": "km" }));
    let polygons = f[0]["geometry"]["coordinates"].as_array().unwrap();
    assert_eq!(polygons.iter().map(|p| p.as_array().unwrap().len()).collect::<Vec<_>>(), [2, 1, 1]);
    let turn = |r: &serde_json::Value| {
        let p: Vec<(f64, f64)> = r.as_array().unwrap().iter().map(|p| (p[0].as_f64().unwrap(), p[1].as_f64().unwrap())).collect();
        assert_eq!(p.first(), p.last(), "closed, as the format asks");
        p.windows(2).map(|w| w[0].0 * w[1].1 - w[1].0 * w[0].1).sum::<f64>()
    };
    assert!(turn(&polygons[0][0]) > 0.0 && turn(&polygons[0][1]) < 0.0);
}

/// The area a program counts that reads the file: outlines less their holes, polygon by polygon.
fn read_back(rings: Vec<Vec<Point2D>>) -> (f64, usize) {
    let rings = rings.into_iter().map(|r| r.into_iter().map(|p| (p.x, p.y)).collect()).collect();
    let text = plottracer_engine::csv_export::stringify_pretty(&geojson(&[NamedShape { name: "A".into(), kind: ShapeKind::Area, rings }], None));
    let j: serde_json::Value = serde_json::from_str(&text).unwrap();
    let g = &j["features"][0]["geometry"];
    let one = [g["coordinates"].clone()];
    let polygons = if g["type"] == "Polygon" { &one[..] } else { g["coordinates"].as_array().unwrap() };
    let signed = |r: &serde_json::Value| {
        let p: Vec<(f64, f64)> = r.as_array().unwrap().iter().map(|p| (p[0].as_f64().unwrap(), p[1].as_f64().unwrap())).collect();
        p.windows(2).map(|w| w[0].0 * w[1].1 - w[1].0 * w[0].1).sum::<f64>() / 2.0
    };
    let mut all = 0.0;
    for p in polygons {
        for (i, r) in p.as_array().unwrap().iter().enumerate() {
            let a = signed(r);
            assert!((a > 0.0) == (i == 0), "an outline turns left and a hole right: {p}");
            all += a;
        }
    }
    (all, polygons.len())
}

#[test]
fn geojson_of_crossing_rings_has_the_area_shown() {
    let cases = [
        ("two that overlap", vec![square(0.0, 0.0, 10.0), ring(&[(5.0, 0.5), (15.0, 0.5), (15.0, 9.5), (5.0, 9.5)])]),
        ("a hole past the edge", vec![square(0.0, 0.0, 10.0), ring(&[(5.0, 2.0), (8.0, 1.0), (14.0, 5.0), (8.0, 8.0), (5.0, 8.0)])]),
        ("an outline across itself", vec![ring(&[(0.0, 0.0), (10.0, 10.0), (10.0, 0.0), (0.0, 10.0)])]),
        ("a star", vec![ring(&[(50.0, 0.0), (80.0, 90.0), (5.0, 35.0), (95.0, 35.0), (20.0, 90.0)])]),
        ("a corner on the other's side", vec![square(0.0, 0.0, 10.0), ring(&[(10.0, 5.0), (20.0, 0.0), (20.0, 10.0)])]),
        ("a side along the other's", vec![square(0.0, 0.0, 10.0), ring(&[(10.0, 2.0), (20.0, 2.0), (20.0, 8.0), (10.0, 8.0)])]),
        ("a hole on the edge", vec![square(0.0, 0.0, 10.0), ring(&[(0.0, 2.0), (4.0, 2.0), (4.0, 8.0), (0.0, 8.0)])]),
        ("the same twice", vec![square(0.0, 0.0, 10.0), square(0.0, 0.0, 10.0), square(30.0, 0.0, 10.0)]),
    ];
    for (what, rings) in cases {
        let shown = area(&rings);
        let (read, _) = read_back(rings);
        assert!((read - shown).abs() < 1e-3 * shown.max(1.0), "{what}: {read} for {shown}");
    }
    assert_eq!(read_back(vec![ring(&[(0.0, 0.0), (10.0, 10.0), (10.0, 0.0), (0.0, 10.0)])]).1, 2, "a bow tie is two triangles");
}
