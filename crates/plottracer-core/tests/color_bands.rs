//! Which keys are drawn in bands, and what the edges of their bands are worth.
use plottracer_core::algorithms::color_bands::{band_at, band_holding, bands_of, edges_of};
use plottracer_core::algorithms::color_bar::{sample_any_color_bar, ColorBarStrip, Point2D};
use plottracer_core::algorithms::color_scale::{ColorScale, ColorScaleTick};

/// A key `long` px long and 12 thick, its color at every place given.
fn strip(long: usize, color: impl Fn(f64, usize) -> [f64; 3]) -> ColorBarStrip {
    let mut px = Vec::new();
    for y in 0..12 {
        for x in 0..long {
            let c = color((x as f64 + 0.5) / long as f64, y * long + x);
            px.extend([c[0].round() as u8, c[1].round() as u8, c[2].round() as u8, 255]);
        }
    }
    let at = |x: usize| Point2D { x: x as f64, y: 6.0 };
    sample_any_color_bar(&px, long, 12, at(0), at(long - 1), Some(7.0)).unwrap()
}

const FROM: [f64; 3] = [250.0, 240.0, 200.0];
const TO: [f64; 3] = [20.0, 60.0, 130.0];

fn mix(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    [0, 1, 2].map(|c| a[c] + (b[c] - a[c]) * t)
}

/// A scan's noise, the same each time.
fn noise(i: usize, by: f64) -> f64 {
    (((i * 7919 + 104729) % 1009) as f64 / 1009.0 - 0.5) * 2.0 * by
}

#[test]
fn a_ramp_is_never_bands_however_pale_or_long() {
    for long in [40, 80, 200, 500, 1500] {
        for reach in [0.12, 0.25, 0.5, 1.0] {
            for by in [0.0, 3.0] {
                let s = strip(long, |t, i| mix(FROM, TO, t * reach).map(|v| (v + noise(i, by)).clamp(0.0, 255.0)));
                assert_eq!(bands_of(&s.samples).map(|b| b.len()), None, "{long} px, {reach} of the range, noise {by}");
            }
        }
    }
}

#[test]
fn bands_are_found_with_noise_and_soft_edges_between_them() {
    for n in [2usize, 3, 5, 8, 12, 20] {
        for by in [0.0, 3.0] {
            for soft in [0.0, 1.5] {
                let long = 300;
                let s = strip(long, |t, i| {
                    let at = t * n as f64;
                    let k = (at.floor() as usize).min(n - 1);
                    let own = |k: usize| mix(FROM, TO, k as f64 / (n - 1) as f64);
                    let over = (at - k as f64) * long as f64 / n as f64;
                    let c = if k > 0 && over < soft { mix(own(k - 1), own(k), 0.5) } else { own(k) };
                    c.map(|v| (v + noise(i, by)).clamp(0.0, 255.0))
                });
                let b = bands_of(&s.samples).unwrap_or_else(|| panic!("{n} bands, noise {by}, soft {soft}"));
                assert_eq!(b.len(), n, "noise {by}, soft {soft}");
                for (i, b) in b.iter().enumerate().skip(1) {
                    assert!((b.from - i as f64 / n as f64).abs() < 2.5 / long as f64, "{n}: {} for {i}", b.from);
                }
            }
        }
    }
}

fn four(log: bool, values: (f64, f64)) -> (ColorScale, Vec<plottracer_core::algorithms::color_bands::KeyBand>) {
    let s = strip(400, |t, _| mix(FROM, TO, (t * 4.0).floor().min(3.0) / 3.0));
    let bands = bands_of(&s.samples).unwrap();
    let tick = |x: f64, value| ColorScaleTick { point: Point2D { x, y: 6.0 }, value };
    (ColorScale { ticks: [tick(0.0, values.0), tick(399.0, values.1)], strip: s, log, edges: None }, bands)
}

fn near(got: &[f64], want: &[f64]) {
    assert_eq!(got.len(), want.len());
    for (g, w) in got.iter().zip(want) {
        assert!((g - w).abs() < 0.01 * (want[want.len() - 1] - want[0]).abs(), "{got:?} for {want:?}");
    }
}

#[test]
fn the_edges_are_worth_what_the_two_ticks_say_until_one_is_typed() {
    let (scale, bands) = four(false, (0.0, 100.0));
    let values = |typed: &[(f64, f64)]| edges_of(&scale, &bands, typed).map(|e| e.iter().map(|e| e.value).collect::<Vec<_>>());
    near(&values(&[]).unwrap(), &[0.0, 25.0, 50.0, 75.0, 100.0]);
    // the ones not typed keep between their neighbors
    near(&values(&[(0.25, 1.0)]).unwrap(), &[0.0, 1.0, 34.0, 67.0, 100.0]);
    assert_eq!(values(&[(0.0, 0.0), (0.25, 1.0), (0.5, 5.0), (0.75, 20.0), (1.0, 100.0)]).unwrap(), [0.0, 1.0, 5.0, 20.0, 100.0]);
    // beyond what the ticks said
    let up = values(&[(1.0, 500.0)]).unwrap();
    assert!(up[4] == 500.0 && up.windows(2).all(|w| w[1] > w[0]), "{up:?}");
    assert_eq!(values(&[(0.25, 30.0), (0.5, 10.0)]), None);
}

#[test]
fn a_key_that_runs_down_or_in_powers_of_ten_has_its_edges_in_its_own_order() {
    let (scale, bands) = four(false, (100.0, 0.0));
    let e = edges_of(&scale, &bands, &[]).unwrap();
    near(&e.iter().map(|e| 100.0 - e.value).collect::<Vec<_>>(), &[0.0, 25.0, 50.0, 75.0, 100.0]);
    assert_eq!(band_at(&e, 0.1).map(|b| (b.0, b.1 .1.round())), Some((0, 100.0)));
    let (scale, bands) = four(true, (1.0, 1e4));
    let e = edges_of(&scale, &bands, &[]).unwrap();
    near(&e.iter().map(|e| e.value.log10()).collect::<Vec<_>>(), &[0.0, 1.0, 2.0, 3.0, 4.0]);
}

#[test]
fn a_value_is_in_one_band_and_an_edge_s_value_in_the_one_above() {
    let (scale, bands) = four(false, (0.0, 100.0));
    let e = edges_of(&scale, &bands, &[(0.0, 0.0), (0.25, 1.0), (0.5, 5.0), (0.75, 20.0), (1.0, 100.0)]).unwrap();
    let held = |v: f64| band_holding(&e, v).and_then(|t| band_at(&e, t)).map(|b| b.1);
    assert_eq!(held(3.0), Some((1.0, 5.0)));
    assert_eq!(held(5.0), Some((5.0, 20.0)));
    assert_eq!(held(100.0), Some((20.0, 100.0)));
    assert_eq!((held(-1.0), held(101.0)), (None, None));
}
