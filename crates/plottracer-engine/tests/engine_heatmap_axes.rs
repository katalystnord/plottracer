//! A heatmap's corners, counts and key, on figures drawn here so each case is known.

use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_engine::data_area::DataArea;
use plottracer_engine::heatmap_axes::{heatmap_from_labels, key_crops, key_from_labels, with_key_labels, HeatmapAxis, KeyFromLabels};
use plottracer_engine::label_calibration::{AxesFromLabels, AxisFromLabels, AxisRead, LabelPair, Side};
use plottracer_engine::picture_axes::{CropRead, Detection, Picture};

struct Figure {
    d: Vec<u8>,
    w: usize,
    h: usize,
}

impl Figure {
    fn new(w: usize, h: usize) -> Figure {
        Figure { d: vec![255; w * h * 4], w, h }
    }

    fn fill(&mut self, [x0, y0, x1, y1]: [usize; 4], color: impl Fn(usize, usize) -> [u8; 3]) {
        for y in y0..y1 {
            for x in x0..x1 {
                self.d[(y * self.w + x) * 4..][..3].copy_from_slice(&color(x, y));
            }
        }
    }

    fn src(&self) -> Picture<'_> {
        Picture { data: &self.d, width: self.w, height: self.h }
    }
}

/// The key's labels as the detector boxes them and the reader reads them, with ink in each.
fn key(f: &mut Figure, labels: &[(f64, f64, &str)]) -> Option<Result<KeyFromLabels, String>> {
    let mut dets = Vec::new();
    let mut reads = Vec::new();
    for &(cx, cy, text) in labels {
        let b = IBox { x0: cx - 8.0, y0: cy - 5.0, x1: cx + 8.0, y1: cy + 5.0 };
        f.fill([b.x0 as usize, b.y0 as usize, b.x1 as usize, b.y1 as usize], |x, _| if x % 3 == 0 { [255; 3] } else { [0; 3] });
        dets.push(Detection { cls: "key_tick_label".into(), r#box: IBox { x0: b.x0 - 3.0, y0: b.y0 - 3.0, x1: b.x1 + 3.0, y1: b.y1 + 3.0 }, score: 0.9 });
        reads.push(vec![CropRead { text: text.into(), confidence: 95.0 }]);
    }
    let crops = key_crops(&dets, f.w as f64, f.h as f64);
    key_from_labels(&dets, &crops, &reads, f.src())
}

fn ramp(t: f64) -> [u8; 3] {
    [(40.0 + 200.0 * t) as u8, 60, (240.0 - 200.0 * t) as u8]
}

#[test]
fn an_upright_key_is_its_strip_inside_the_frame_with_the_values_across_from_their_numbers() {
    let mut f = Figure::new(300, 300);
    f.fill([200, 40, 220, 240], |_, _| [0; 3]);
    f.fill([201, 41, 219, 239], |_, y| ramp((y - 41) as f64 / 198.0));
    let k = key(&mut f, &[(240.0, 60.0, "30"), (240.0, 140.0, "20"), (240.0, 220.0, "10")]).unwrap().unwrap();
    assert_eq!(k.corners, [(201.0, 239.0), (219.0, 41.0)]);
    let (a, b) = (k.values[0], k.values[1]);
    assert_eq!((a.0, a.2, b.2, k.log), (210.0, 10.0, 30.0, false));
    assert!((a.1 - 220.0).abs() <= 0.5 && (b.1 - 60.0).abs() <= 0.5, "{k:?}");
}

#[test]
fn a_level_key_with_no_frame_ends_where_its_colors_do_and_print_beside_it_is_no_key() {
    let mut f = Figure::new(300, 200);
    f.fill([40, 100, 260, 115], |x, _| ramp((x - 40) as f64 / 220.0));
    // a line of print on the labels' other side
    f.fill([60, 145, 240, 153], |x, _| if x % 5 < 2 { [0; 3] } else { [255; 3] });
    let k = key(&mut f, &[(40.0, 128.0, "0"), (150.0, 128.0, "50"), (259.0, 128.0, "100")]).unwrap().unwrap();
    assert_eq!(k.corners, [(40.0, 115.0), (260.0, 100.0)]);
}

#[test]
fn a_key_in_bands_has_the_numbers_at_its_edges_and_a_figure_without_a_key_has_none() {
    let mut f = Figure::new(300, 200);
    f.fill([40, 100, 260, 115], |x, _| ramp(((x - 40) / 44) as f64 / 4.0));
    // "50" stands in the middle of a band, so it says nothing of an edge
    let k = key(&mut f, &[(40.0, 128.0, "0"), (150.0, 128.0, "50"), (259.0, 128.0, "100")]).unwrap().unwrap();
    assert_eq!(k.corners, [(40.0, 115.0), (260.0, 100.0)]);
    assert_eq!(k.edges, [(0.0, 0.0), (1.0, 100.0)]);
    assert_eq!(key(&mut Figure::new(300, 200), &[]), None);
}

/// A bubble chart's size key stands over its color key, and the detector calls the numbers of both a legend's.
#[test]
fn a_legends_numbers_beside_a_strip_of_changing_color_are_a_color_keys() {
    let mut f = Figure::new(300, 300);
    f.fill([200, 140, 220, 240], |_, y| ramp((y - 140) as f64 / 100.0));
    for (y, r) in [(40usize, 4), (70, 6), (100, 8)] {
        f.fill([210 - r, y - r, 210 + r, y + r], |_, _| [0; 3]);
    }
    let at = [40.0, 70.0, 100.0, 150.0, 190.0, 230.0];
    let mut dets = Vec::new();
    for cy in at {
        f.fill([232, cy as usize - 5, 248, cy as usize + 5], |x, _| if x % 3 == 0 { [255; 3] } else { [0; 3] });
        dets.push(Detection { cls: "legend_label".into(), r#box: IBox { x0: 229.0, y0: cy - 8.0, x1: 251.0, y1: cy + 8.0 }, score: 0.7 });
    }
    let named: Vec<bool> = with_key_labels(&dets, f.src()).iter().map(|d| d.cls == "key_tick_label").collect();
    assert_eq!(named, [false, false, false, true, true, true]);
    let mut no_strip = Figure::new(300, 300);
    no_strip.fill([200, 140, 220, 240], |_, _| [90, 90, 200]);
    assert_eq!(with_key_labels(&dets, no_strip.src()), dets, "a legend's own swatch is no color key");
}

fn no_numbers(axis: char) -> AxisFromLabels {
    AxisFromLabels { axis, outcome: Err("no numbers were read along it".into()), pairs: vec![], unused: vec![], past: None }
}

fn numbers(axis: char, pairs: &[(f64, f64)]) -> AxisFromLabels {
    let pairs = pairs
        .iter()
        .map(|&(at, value)| LabelPair { value, label: value.to_string(), label_box: IBox { x0: 0.0, y0: 0.0, x1: 1.0, y1: 1.0 }, tick: if axis == 'x' { [at, 160.0] } else { [50.0, at] }, vetted: None })
        .collect();
    AxisFromLabels { axis, outcome: Ok(AxisRead { log: false, side: Side::Bottom, second: None }), pairs, unused: vec![], past: None }
}

/// Cells 40 px wide and 30 high from (50, 40), five by four.
fn cells(color: impl Fn(usize, usize) -> [u8; 3]) -> Figure {
    let mut f = Figure::new(300, 220);
    f.fill([50, 40, 250, 160], |x, y| color((x - 50) / 40, (y - 40) / 30));
    f
}

fn read(x: AxisFromLabels, y: AxisFromLabels, labels: &[IBox]) -> AxesFromLabels {
    // the detector's area is a few px off
    let data_area = Some(DataArea { x: 47.0, y: 42.0, width: 206.0, height: 115.0 });
    AxesFromLabels { x, y, points: None, data_area, tick_labels: Some(labels.to_vec()), bars: vec![], key: None, right: None, by_bars: false }
}

fn names(at: &[f64], below: bool) -> Vec<IBox> {
    let name = |c: f64| if below { IBox { x0: c - 9.0, y0: 166.0, x1: c + 9.0, y1: 176.0 } } else { IBox { x0: 20.0, y0: c - 5.0, x1: 44.0, y1: c + 5.0 } };
    at.iter().map(|&c| name(c)).collect()
}

#[test]
fn names_make_categories_counted_even_where_one_was_missed_and_the_corners_are_the_cells() {
    let f = cells(|c, r| [(40 * c) as u8, (60 * r) as u8, 120]);
    let labels = [names(&[70.0, 110.0, 190.0, 230.0], true), names(&[55.0, 85.0, 115.0, 145.0], false)].concat();
    let h = heatmap_from_labels(&read(no_numbers('x'), no_numbers('y'), &labels), f.src()).unwrap();
    assert_eq!(h.corners, IBox { x0: 50.0, y0: 40.0, x1: 250.0, y1: 160.0 });
    assert_eq!((h.x, h.y, h.columns, h.rows), (HeatmapAxis::Categories, HeatmapAxis::Categories, Some(5), Some(4)));
}

#[test]
fn a_name_read_as_a_number_makes_no_scale() {
    let f = cells(|c, r| [(40 * c) as u8, (60 * r) as u8, 120]);
    let labels = [names(&[70.0, 110.0, 150.0, 190.0, 230.0], true), names(&[55.0, 85.0, 115.0, 145.0], false)].concat();
    let one = |at: &[(f64, f64)]| AxisFromLabels { outcome: Err("only one number was read along it; two are needed".into()), ..numbers('x', at) };
    let h = heatmap_from_labels(&read(one(&[(110.0, -441.0)]), no_numbers('y'), &labels), f.src()).unwrap();
    assert_eq!((h.x, h.columns), (HeatmapAxis::Categories, Some(5)));
    // most of them numbers: a scale that could not be read
    let h = heatmap_from_labels(&read(one(&[(70.0, 1.0), (110.0, 7.0), (190.0, 2.0)]), no_numbers('y'), &labels), f.src()).unwrap();
    assert!(matches!(h.x, HeatmapAxis::Values { ends: None, .. }));
}

#[test]
fn numbers_at_the_edges_and_numbers_under_the_middles_both_give_the_corners_values() {
    // colors too close to tell the columns apart: the numbers under them still count them
    let f = cells(|c, r| [(200 + c) as u8, (60 * r) as u8, 120]);
    let x = numbers('x', &[(70.0, 0.0), (110.0, 0.1), (150.0, 0.2), (190.0, 0.3), (230.0, 0.4)]);
    let y = numbers('y', &[(161.0, 0.0), (100.0, 10.0), (40.0, 20.0)]);
    let h = heatmap_from_labels(&read(x, y, &[]), f.src()).unwrap();
    assert_eq!((h.x, h.columns), (HeatmapAxis::Values { ends: Some((-0.05, 0.45)), log: false }, Some(5)));
    assert_eq!(h.y, HeatmapAxis::Values { ends: Some((0.0, 20.0)), log: false });
}

#[test]
fn a_picture_that_is_no_grid_of_cells_is_not_counted() {
    // four quarters with clear boundaries between them, each shaded from corner to corner
    let quarters = |shade: f64| {
        let mut f = Figure::new(300, 220);
        f.fill([50, 40, 250, 160], |x, y| [if x < 150 { 40 } else { 200 }, if y < 100 { 40 } else { 200 }, (shade * ((x - 50) % 100 + (y - 40) % 60) as f64) as u8]);
        let read = read(numbers('x', &[(50.0, 0.0), (250.0, 5.0)]), numbers('y', &[(160.0, 0.0), (40.0, 5.0)]), &[]);
        let h = heatmap_from_labels(&read, f.src()).unwrap();
        (h.columns, h.rows)
    };
    assert_eq!(quarters(0.0), (Some(2), Some(2)));
    assert_eq!(quarters(1.0), (None, None));
}
