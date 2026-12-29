//! Pies of known shares, `fixtures/pies`. Cases: docs/v3.8-autotrace-cases.md.

use plottracer_core::algorithms::pie_read::{read_pie, PieMiss, PieRead};
use plottracer_core::algorithms::sample_pixel::PixelSource;
use std::path::Path;

fn read(file: &str) -> Result<PieRead, PieMiss> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(file);
    let mut decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap()));
    decoder.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().unwrap();
    let mut data = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut data).unwrap();
    read_pie(&PixelSource { data: &data, width: info.width as usize, height: info.height as usize }, [255.0; 3])
}

/// Every share within half a point of a hundred, clockwise from the top (`backwards`: from three o'clock, the other way).
fn shares(name: &str, want: &[f64], backwards: bool) -> PieRead {
    let pie = read(&format!("fixtures/pies/{name}.png")).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    let mut got: Vec<f64> = pie.slices.iter().map(|s| (s.to - s.from) / std::f64::consts::TAU * 100.0).collect();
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
    assert_eq!(pie.slices.iter().map(|s| s.pulled_out).collect::<Vec<_>>(), [false, true, false, false, false]);
}

#[test]
fn a_small_picture_and_many_slices() {
    shares("small", &SOILS, false);
    shares("many", &[18.0, 15.0, 13.0, 12.0, 10.0, 9.0, 8.0, 7.0, 5.0, 3.0], false);
    shares("one-half", &[50.0, 50.0], false);
}

#[test]
fn what_cannot_be_read_is_refused() {
    assert!(read("fixtures/pies/all-pulled-out.png").is_err());
    assert_eq!(read("samples/pie-tilted-market-segments.png"), Err(PieMiss::NoCircle));
    assert!(read("samples/xy-multiseries-modulus.png").is_err());
}
