//! Numbers printed with a space between their thousands, as SI has it: 80 000.
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_engine::picture_axes::{picture_axes, BandWord, CropRead, Detection};

fn det(cls: &str, x0: f64, y0: f64, x1: f64, y1: f64) -> Detection {
    Detection { cls: cls.into(), r#box: IBox { x0, y0, x1, y1 }, score: 0.9 }
}

#[test]
fn a_label_read_whole_is_not_read_again_in_its_pieces() {
    let rows = [(40.0, "80", "000"), (140.0, "60", "000"), (240.0, "40", "000"), (340.0, "20", "000"), (440.0, "0", "")];
    let mut dets = vec![det("plot_area", 108.0, 40.0, 600.0, 440.0)];
    dets.extend(rows.iter().map(|r| det("y_tick_label", 50.0, r.0 - 7.0, 98.0, r.0 + 7.0)));
    let reads: Vec<_> = rows.iter().map(|r| vec![CropRead { text: format!("{} {}", r.1, r.2).trim().into(), confidence: 99.0 }]).collect();
    // the strip along the axis gives each word a box of its own, in the strip's own enlarged pixels
    let strip = plottracer_engine::picture_axes::label_bands(&dets, 640.0, 480.0);
    let (k, b) = strip.iter().enumerate().find(|b| b.1.axis == 'y').map(|(k, b)| (k, *b)).unwrap();
    let word = |t: &str, x0: f64, x1: f64, y: f64| BandWord { text: t.into(), confidence: 90.0, bbox: IBox { x0: (x0 - b.r#box.x0) * b.factor, y0: (y - 7.0 - b.r#box.y0) * b.factor, x1: (x1 - b.r#box.x0) * b.factor, y1: (y + 7.0 - b.r#box.y0) * b.factor } };
    let mut words = vec![Vec::new(); strip.len()];
    words[k] = rows.iter().take(4).flat_map(|r| [word(r.1, 52.0, 66.0, r.0), word(r.2, 71.0, 96.0, r.0)]).collect();
    let y = picture_axes(&dets, &reads, &words, 640.0, 480.0, None).y;
    assert_eq!(y.pairs.iter().map(|p| p.value).collect::<Vec<_>>(), [0.0, 20000.0, 40000.0, 60000.0, 80000.0]);
}
