//! Pies of known shares, `fixtures/pies`. Cases: docs/v3.8-pie-cases.md.

use plottracer_core::algorithms::pie_read::{read_pie, read_pies, PieMiss, PieRead};
use plottracer_core::algorithms::sample_pixel::PixelSource;
use std::path::Path;

fn with<T>(file: &str, read: impl Fn(&PixelSource) -> T) -> T {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(file);
    let mut decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap()));
    decoder.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().unwrap();
    let mut data = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut data).unwrap();
    read(&PixelSource { data: &data, width: info.width as usize, height: info.height as usize })
}

fn read(file: &str) -> Result<PieRead, PieMiss> {
    with(file, |src| read_pie(src, [255.0; 3]))
}

/// Every share within half a point of a hundred, clockwise from the top (`backwards`: from three o'clock, the other way).
fn shares(name: &str, want: &[f64], backwards: bool) -> PieRead {
    let pie = read(&format!("fixtures/pies/{name}.png")).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    let mut got: Vec<f64> = pie.slices.iter().map(|s| (s.to - s.from) / pie.sweep * 100.0).collect();
    assert_eq!(got.len(), want.len(), "{name}: {got:?}");
    if backwards {
        got.reverse();
    }
    let fits = |from: usize| want.iter().enumerate().all(|(i, w)| (got[(i + from) % got.len()] - w).abs() < 0.5);
    assert!(if backwards { (0..got.len()).any(fits) } else { fits(0) }, "{name}: {got:?}, not {want:?}");
    pie
}

const SOURCES: [f64; 5] = [41.0, 30.0, 20.0, 2.0, 7.0];
const SOILS: [f64; 4] = [12.0, 33.0, 40.0, 15.0];

#[test]
fn numbers_printed_on_the_slices_do_not_count() {
    shares("plain", &SOURCES, false);
}

#[test]
fn a_pie_drawn_the_other_way_round() {
    shares("other-way", &SOURCES, true);
}

#[test]
fn a_donut_wide_or_thin() {
    shares("donut", &SOILS, false);
    shares("thin-donut", &SOILS, false);
}

#[test]
fn slices_told_by_the_lines_between_them_alone() {
    shares("outlined", &SOILS, false);
    shares("grays", &SOILS, false);
}

#[test]
fn a_slice_pulled_out_is_measured_between_its_neighbors() {
    let pie = shares("pulled-out", &SOURCES, false);
    assert_eq!(pie.slices.iter().map(|s| s.pulled_out > 0.0).collect::<Vec<_>>(), [false, true, false, false, false]);
    assert!((pie.slices[1].pulled_out - 0.12).abs() < 0.02, "{}", pie.slices[1].pulled_out);
}

#[test]
fn a_small_picture_and_many_slices() {
    shares("small", &SOILS, false);
    shares("many", &[18.0, 15.0, 13.0, 12.0, 10.0, 9.0, 8.0, 7.0, 5.0, 3.0], false);
    shares("one-half", &[50.0, 50.0], false);
}

#[test]
fn slices_that_all_stand_apart() {
    shares("all-pulled-out", &SOILS, false);
}

#[test]
fn a_tilted_pie_is_measured_on_its_top_without_the_wall_below() {
    let pie = shares("tilted", &SOURCES, false);
    assert!((pie.b / pie.r - 0.6).abs() < 0.01, "{} by {}", pie.r, pie.b);
    assert_eq!(pie.meets(), (0.0, 0.0), "drawn without perspective");
}

#[test]
fn in_perspective_the_slices_meet_above_the_middle() {
    let pie = shares("perspective", &SOILS, false);
    assert!((pie.meets().1 + 0.2).abs() < 0.02, "{:?}", pie.meets());
}

#[test]
fn half_a_pie_and_a_gauge_run_from_where_they_begin_to_where_they_end() {
    for (name, sweep) in [("half", 180.0), ("gauge", 240.0)] {
        let pie = shares(name, &SOILS, false);
        assert!((pie.sweep.to_degrees() - sweep).abs() < 1.0, "{name}: {}", pie.sweep.to_degrees());
    }
}

#[test]
fn every_pie_of_a_figure_is_found() {
    let pies = with("fixtures/pies/several.png", |src| read_pies(src, [255.0; 3])).unwrap();
    assert_eq!(pies.iter().map(|p| p.slices.len()).collect::<Vec<_>>(), [4, 5], "from the left");
    assert_eq!(read("fixtures/pies/several.png"), Err(PieMiss::Several(2)));
}

#[test]
fn what_cannot_be_read_is_refused() {
    assert!(read("samples/xy-multiseries-modulus.png").is_err());
}

#[test]
fn two_circles_that_cross_are_no_pie() {
    let pies = with("fixtures/pies/venn.png", |src| read_pies(src, [255.0; 3])).unwrap();
    assert_eq!(pies.iter().map(|p| p.x < 700.0).collect::<Vec<_>>(), [true]);
}

#[test]
fn a_title_in_the_color_of_a_slice_does_not_pull_it_out() {
    let pie = shares("title-in-its-color", &[50.0, 30.0, 14.0, 6.0], false);
    assert!(pie.slices.iter().all(|s| s.pulled_out == 0.0), "{:?}", pie.slices);
}

/// Of the tilted one the walls between its slices are seen: none of them is a slice. The flat one has thin lines only.
#[test]
fn slices_of_one_color_with_walls_or_lines_between_them() {
    let pies = with("fixtures/pies/one-color.png", |src| read_pies(src, [255.0; 3])).unwrap();
    assert_eq!(pies.len(), 2);
    for pie in pies {
        let got: Vec<f64> = pie.slices.iter().map(|s| (s.to - s.from) / pie.sweep * 100.0).collect();
        assert_eq!(got.len(), 5, "{got:?}");
        assert!(got.iter().zip([25.0, 22.0, 20.0, 17.0, 16.0]).all(|(g, w)| (g - w).abs() < 1.2), "{got:?}");
    }
}
