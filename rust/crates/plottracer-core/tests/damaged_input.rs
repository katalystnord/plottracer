//! Input no healthy caller sends, and the answer each function owes it: an ordinary "nothing here", in ordinary time,
//! never a panic (in wasm a panic blanks the window) and never a walk without an end. Each case was found by the
//! no-panic check (rust/wasm/nopanic) and failed before its fix.
use plottracer_core::algorithms::axis_ticks::{self, detect_axis_ticks, find_axis_ticks};
use plottracer_core::algorithms::bar_split::run_columns_from_members;
use plottracer_core::algorithms::blob_detect::{marker_centres, Blob, BlobBox};
use plottracer_core::algorithms::category_extent::CategoryAxis;
use plottracer_core::algorithms::color_bar::{self, sample_color_bar};
use plottracer_core::algorithms::curve_fit::solve_linear_system;
use plottracer_core::algorithms::error_bar_find::{find_error_ends, AbsentWhy, ErrorEnd, RasterImage};
use plottracer_core::algorithms::error_capture;
use plottracer_core::algorithms::geometry::{eval_spline, fit_natural_spline, NaturalSpline};
use plottracer_core::algorithms::grid_detect::{detect_dividers, ScanAxis};
use plottracer_core::algorithms::marker_fit::{fit_markers, split_blob, template_of, MarkerTemplate};
use plottracer_core::algorithms::marker_shape::marker_shape;
use plottracer_core::algorithms::nonlinear_fit::FIT_MODELS;
use plottracer_core::algorithms::sample_pixel::PixelSource;
use plottracer_core::algorithms::segment_fill::Point2D;
use plottracer_core::algorithms::spider_trace::{trace_spider_along_spokes, SpiderTraceOptions, SpokeRay};

/// A filled square of side `n` at (x0, y0) in a `w`-wide image.
fn square(x0: i64, y0: i64, n: i64, w: i64) -> Vec<i64> {
    (0..n * n).map(|k| (y0 + k / n) * w + x0 + k % n).collect()
}

#[test]
fn an_image_with_no_width_holds_no_markers_and_no_columns() {
    let pix = square(10, 10, 5, 100);
    for w in [0, -1] {
        assert_eq!(marker_shape(&pix, w), None);
        assert_eq!(template_of(&pix, w).offsets, vec![]);
        assert_eq!(split_blob(&pix, w, &[template_of(&pix, 100)], 0.9), None);
    }
    assert!(run_columns_from_members(&[5, 6, 7], 0, CategoryAxis::X).is_empty());
}

fn blob(members: Vec<i32>) -> Blob {
    let bbox = BlobBox { min_x: 10.0, min_y: 10.0, max_x: 15.0, max_y: 15.0 };
    Blob { centroid: Point2D { x: 12.5, y: 12.5 }, area: members.len() as f64, diameter: 5.0, bbox, members: Some(members) }
}

#[test]
fn a_blob_whose_members_cannot_be_one_blob_keeps_its_centroid() {
    let members: Vec<i32> = square(10, 10, 5, 100).iter().map(|&i| i as i32).collect();
    let centroid = vec![Point2D { x: 12.5, y: 12.5 }];
    assert_eq!(marker_centres(&blob(members.clone()), 0, Default::default()), centroid);
    let mut stray = members;
    stray[0] = i32::MAX;
    assert_eq!(marker_centres(&blob(stray), 100, Default::default()), centroid);
}

#[test]
fn a_stray_pixel_far_away_does_not_size_the_markers_grid() {
    for far in [i32::MAX as i64, i64::MAX, i64::MIN] {
        let mut pix = square(10, 10, 5, 100);
        pix[0] = far;
        // 24 pixels of the square and the stray one, and neither encloses any paper
        assert_eq!(marker_shape(&pix, 100).unwrap().fill, 1.0);
    }
}

#[test]
fn a_template_with_a_stray_offset_fits_nothing() {
    let two: Vec<i64> = [square(10, 10, 7, 100), square(30, 10, 7, 100), square(17, 13, 1, 100)].concat();
    for far in [i64::MAX, i64::MIN, 1 << 31, 400] {
        let mut t: MarkerTemplate = template_of(&square(0, 0, 7, 100), 100);
        t.offsets[0].0 = far;
        // not the pixels of one marker, so nothing is fitted with it
        assert_eq!(split_blob(&two, 100, &[t], 0.9), None);
    }
}

#[test]
fn a_walk_far_past_the_image_ends() {
    let (w, h) = (60usize, 40usize);
    let rgba = vec![255u8; w * h * 4];
    let src = PixelSource { data: &rgba, width: w, height: h };
    let p = |x: f64, y: f64| axis_ticks::Point2D { x, y };
    for far in [1e308, 1e12, f64::INFINITY, -1e12] {
        assert!(detect_axis_ticks(&src, p(far, 30.0), p(50.0, 30.0), p(0.0, 1.0), &Default::default()).candidates.is_empty());
        assert!(find_axis_ticks(&src, p(far, 30.0), p(50.0, 30.0), p(0.0, 1.0), &Default::default()).result.candidates.is_empty());
        let plot = [p(far, 30.0), p(50.0, 30.0), p(5.0, 5.0), p(50.0, 5.0)];
        assert!(detect_dividers(&rgba, w, h, &plot, ScanAxis::X, &Default::default()).candidates.is_empty());
    }
}

#[test]
fn a_spoke_is_walked_to_the_image_edge_and_no_further() {
    let (w, h) = (60usize, 40usize);
    let mut mask = vec![0u8; w * h];
    for x in 40..43 {
        mask[20 * w + x] = 1;
    }
    let trace = |length_px: f64, o: SpiderTraceOptions| trace_spider_along_spokes(&mask, w, h, (10.0, 20.0), &[SpokeRay { ux: 1.0, uy: 0.0, length_px }], &o);
    let near = trace(45.0, Default::default());
    assert_eq!(near[0].runs.len(), 1);
    for far in [1e12, 1e308, f64::INFINITY] {
        assert_eq!(trace(far, Default::default())[0].runs, near[0].runs);
    }
    // a step that never advances samples nothing
    for step in [0.0, -1.0, 1e-300, f64::NAN] {
        assert!(trace(45.0, SpiderTraceOptions { step, ..Default::default() })[0].runs.is_empty());
    }
}

#[test]
fn a_key_thicker_than_the_image_reads_as_the_whole_image_across() {
    let (w, h) = (120usize, 9usize);
    let rgba: Vec<u8> = (0..w * h).flat_map(|i| [(i % w * 2) as u8, 0, 255 - (i % w * 2) as u8, 255]).collect();
    let read = |t: f64| sample_color_bar(&rgba, w, h, color_bar::Point2D { x: 0.0, y: 4.0 }, color_bar::Point2D { x: 119.0, y: 4.0 }, Some(t)).unwrap();
    let whole = read(1000.0);
    for t in [1e12, 1e308, f64::INFINITY] {
        let s = read(t);
        assert_eq!(s.samples, whole.samples);
        assert_eq!(s.thickness, t);
    }
}

#[test]
fn a_fit_model_missing_a_parameter_has_no_value() {
    for m in FIT_MODELS.iter() {
        let short = vec![1.0; m.param_names.len() - 1];
        assert!(m.evaluate(&short, 2.0).is_nan(), "{}", m.label);
        assert!(m.format_equation(&short).contains("NaN"), "{}", m.label);
        assert!(m.evaluate(&[], 2.0).is_nan());
    }
}

#[test]
fn a_system_whose_matrix_does_not_match_is_refused() {
    let a = vec![vec![1.0, 0.0], vec![0.0, 1.0]];
    assert_eq!(solve_linear_system(&a, &[3.0, 4.0]), Ok(vec![3.0, 4.0]));
    assert!(solve_linear_system(&a, &[3.0, 4.0, 5.0]).is_err());
    assert!(solve_linear_system(&[vec![1.0], vec![0.0]], &[3.0, 4.0]).is_err());
}

#[test]
fn an_image_with_no_pixels_has_no_error_bars() {
    let at = |x: f64, y: f64| error_capture::Point2D { x, y };
    for (width, height) in [(0, 0), (0, 5), (5, 0)] {
        let img = RasterImage { data: &[], width, height };
        let ends = find_error_ends(&img, at(1.0, 1.0), at(0.0, 1.0), [255.0; 3], 50.0, 50.0);
        assert_eq!(ends, [ErrorEnd::Absent { why: AbsentWhy::NoStem }; 2]);
    }
}

#[test]
fn a_blob_with_a_pixel_far_from_the_rest_fits_no_markers() {
    let w = 40;
    let block: Vec<i64> = (0..25).map(|k| (3 + k / 5) * w + 4 + k % 5).collect();
    let template = [template_of(&block, w)];
    assert_eq!(fit_markers(&block, w, &template).len(), 1);
    for stray in [i64::MAX, i64::MIN, 1 << 40] {
        let mut damaged = block.clone();
        damaged[3] = stray;
        assert_eq!(fit_markers(&damaged, w, &template), vec![]);
    }
}

#[test]
fn a_spline_missing_a_knot_has_no_value() {
    let whole = fit_natural_spline(&[0.0, 1.0, 4.0, 9.0]);
    assert!(eval_spline(&whole, 1.5).value.is_finite());
    assert!(eval_spline(&NaturalSpline { values: vec![], m: vec![] }, 1.5).value.is_nan());
    assert!(eval_spline(&NaturalSpline { values: whole.values, m: vec![0.0] }, 1.5).value.is_nan());
}

#[test]
fn a_grid_of_more_cells_than_any_figure_has_is_no_grid() {
    use plottracer_core::model::heatmap_grid::cells_of;
    let edges = |n: usize| (0..=n).map(|i| i as f64).collect::<Vec<f64>>();
    assert_eq!(cells_of(&edges(1000), &edges(1000)).map(|c| c.len()), Some(1_000_000));
    assert!(cells_of(&edges(1000), &edges(1001)).is_none());
}

#[test]
fn a_dataset_of_more_slots_than_memory_holds_is_refused() {
    use plottracer_core::model::date_conversion::{Clock, Utc};
    use plottracer_core::model::plot_data::{DeserializeResult, PlotData};
    let read = |n: usize| {
        let points: Vec<_> = (0..n).map(|i| serde_json::json!({ "x": i, "y": 1, "tuple": i, "group": 0 })).collect();
        let names: Vec<String> = (0..n).map(|i| format!("g{i}")).collect();
        let file = serde_json::json!({ "version": [4, 2], "axesColl": [], "datasetColl": [{ "name": "d", "groupNames": names, "data": points }] });
        PlotData::new().deserialize(&file, &Clock::new(0.0, &Utc))
    };
    assert!(matches!(read(50), DeserializeResult::Version4(_)));
    assert!(matches!(read(4500), DeserializeResult::Failed));
}
