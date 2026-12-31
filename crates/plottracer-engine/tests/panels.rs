//! A picture with several plots in it: where each of them is.
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_engine::panels::{panels, piece_view, pieces};
use plottracer_engine::picture_axes::{Detection, Picture};

const W: usize = 1000;
const H: usize = 600;

fn at(x0: f64, y0: f64, x1: f64, y1: f64) -> IBox {
    IBox { x0, y0, x1, y1 }
}

/// Frames drawn on a ground of one color.
fn drawn(ground: u8, frames: &[IBox]) -> Vec<u8> {
    let mut px = [ground, ground, ground, 255].repeat(W * H);
    for f in frames {
        let [x0, y0, x1, y1] = [f.x0, f.y0, f.x1, f.y1].map(|v| v as usize);
        for y in y0..y1 {
            for x in x0..x1 {
                if y == y0 || y == y1 - 1 || x == x0 || x == x1 - 1 {
                    px[(y * W + x) * 4..][..3].fill(255 - ground);
                }
            }
        }
    }
    px
}

fn cut(ground: u8, frames: &[IBox]) -> Vec<IBox> {
    pieces(Picture { data: &drawn(ground, frames), width: W, height: H })
}

fn det(cls: &str, b: IBox) -> Detection {
    Detection { cls: cls.into(), r#box: b, score: 0.9 }
}

/// A plot as the detector sees it: numbers left of it and under it.
fn plot(b: IBox) -> Vec<Detection> {
    let mut out = vec![det("plot_area", b)];
    for i in 0..3 {
        let (x, y) = (b.x0 + 40.0 * i as f64, b.y0 + 40.0 * i as f64);
        out.push(det("x_tick_label", at(x, b.y1 + 5.0, x + 20.0, b.y1 + 15.0)));
        out.push(det("y_tick_label", at(b.x0 - 25.0, y, b.x0 - 5.0, y + 10.0)));
    }
    out
}

fn found(p: &[IBox], seen: &[Vec<Detection>]) -> Vec<IBox> {
    panels(p, seen, W as f64, H as f64)
}

const LEFT: IBox = IBox { x0: 50.0, y0: 50.0, x1: 450.0, y1: 500.0 };
const RIGHT: IBox = IBox { x0: 550.0, y0: 50.0, x1: 950.0, y1: 500.0 };

#[test]
fn plots_side_by_side_are_cut_apart_on_any_ground() {
    assert_eq!(cut(255, &[LEFT, RIGHT]), [LEFT, RIGHT]);
    assert_eq!(cut(0, &[LEFT, RIGHT]), [LEFT, RIGHT]);
}

#[test]
fn four_in_a_square_come_row_by_row() {
    let four = [at(50.0, 40.0, 450.0, 270.0), at(550.0, 40.0, 950.0, 270.0), at(50.0, 330.0, 450.0, 560.0), at(550.0, 330.0, 950.0, 560.0)];
    let p = cut(255, &four);
    assert_eq!(p.len(), 4);
    let seen: Vec<_> = p.iter().map(|b| plot(*b)).collect();
    assert_eq!(found(&p, &seen), four);
}

#[test]
fn a_row_with_one_plot_a_little_lower_is_still_read_from_the_left() {
    let (a, b) = (at(50.0, 60.0, 450.0, 500.0), at(550.0, 50.0, 950.0, 490.0));
    assert_eq!(found(&[b, a], &[plot(b), plot(a)]), [a, b]);
}

#[test]
fn a_single_plot_is_one_piece_and_a_narrow_strip_is_not_cut_off_it() {
    assert_eq!(cut(255, &[LEFT]), [LEFT]);
    // an axis name 60 px wide beside its plot
    let name = at(50.0, 50.0, 110.0, 500.0);
    let p = at(130.0, 50.0, 950.0, 500.0);
    assert_eq!(cut(255, &[name, p]), [at(50.0, 50.0, 950.0, 500.0)]);
}

#[test]
fn an_empty_picture_has_no_pieces() {
    assert!(cut(255, &[]).is_empty());
    assert!(pieces(Picture { data: &[], width: 0, height: 0 }).is_empty());
}

#[test]
fn a_photograph_beside_a_plot_is_not_a_plot() {
    assert_eq!(found(&[LEFT, RIGHT], &[vec![det("plot_area", LEFT)], plot(RIGHT)]), [RIGHT]);
}

#[test]
fn an_inset_is_part_of_its_plot() {
    let mut seen = plot(LEFT);
    seen.extend(plot(at(250.0, 100.0, 420.0, 250.0)));
    assert_eq!(found(&[LEFT], &[seen]), [LEFT]);
}

#[test]
fn two_plots_that_no_gap_divides_each_take_their_labels_along() {
    let whole = at(20.0, 50.0, 950.0, 520.0);
    let (a, b) = (at(50.0, 50.0, 450.0, 500.0), at(500.0, 50.0, 950.0, 500.0));
    let mut seen = plot(a);
    seen.extend(plot(b));
    assert_eq!(found(&[whole], &[seen]), [at(25.0, 50.0, 450.0, 515.0), at(475.0, 50.0, 950.0, 515.0)]);
}

#[test]
fn names_cut_off_a_plot_go_back_to_it() {
    let names = at(60.0, 520.0, 440.0, 580.0);
    assert_eq!(found(&[LEFT, names, RIGHT], &[plot(LEFT), vec![], plot(RIGHT)]), [at(50.0, 50.0, 450.0, 580.0), RIGHT]);
}

#[test]
fn a_title_over_both_plots_is_given_to_neither() {
    let title = at(60.0, 10.0, 940.0, 40.0);
    assert_eq!(found(&[title, LEFT, RIGHT], &[vec![], plot(LEFT), plot(RIGHT)]), [LEFT, RIGHT]);
}

#[test]
fn a_piece_is_shown_with_a_margin_inside_the_picture() {
    assert_eq!(piece_view(&at(2.0, 50.0, 998.0, 500.0), W as f64, H as f64), at(0.0, 44.0, 1000.0, 506.0));
}
