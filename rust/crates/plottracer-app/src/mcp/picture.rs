//! A picture of the figure with its marks, at any zoom, drawn off the screen: the user's view never moves. The marks
//! are the window's own at the size they have there, and magnify with the figure.

use crate::app::PlotTracerApp;
use crate::mcp::marks;
use crate::mcp::state::ViewPlan;
use crate::overlays::{self, Mark, Place};
use crate::raster::Raster;
use egui::epaint::{ImageData, Mesh, Primitive, Vertex};
use egui::{pos2, vec2, ColorImage, Pos2, Rect, TextureId};
use plottracer_engine::base64::bytes_to_base64;
use plottracer_engine::canvas_view::ViewState;
use std::sync::mpsc::{channel, Receiver};

/// The letters the marks are written with, kept between pictures. egui sends only what is new of them.
#[derive(Default)]
pub struct Pen {
    ctx: Option<egui::Context>,
    letters: Option<ColorImage>,
}

struct Drawn {
    meshes: Vec<(Rect, Mesh)>,
    letters: Option<ColorImage>,
    /// From the meshes' points to the picture's pixels.
    points: f32,
}

impl PlotTracerApp {
    /// Start drawing it. The marks are taken as they are now; the painting is another thread's.
    pub(crate) fn agent_picture(&mut self, ctx: &egui::Context, plan: &ViewPlan, with_marks: bool) -> Option<Receiver<Option<String>>> {
        let img = self.w.image.clone()?;
        let drawn = with_marks.then(|| self.marks_apart(plan));
        let (tx, rx) = channel();
        let (plan, ctx) = (plan.clone(), ctx.clone());
        std::thread::Builder::new()
            .name("agent picture".into())
            .spawn(move || {
                let _ = tx.send(paint(&img, &plan, drawn.as_ref()));
                ctx.request_repaint();
            })
            .ok()?;
        Some(rx)
    }

    fn marks_apart(&mut self, plan: &ViewPlan) -> Drawn {
        let mut all: Vec<Mark> = if self.w.marks_hidden { Vec::new() } else { self.canvas_marks() };
        if let Some(m) = self.agents.marks_up(&self.w) {
            all.push(marks::drawn(&m.marks));
        }
        let scale = self.w.view.scale;
        let points = (plan.scale / scale) as f32;
        let view = ViewState { scale, offset_x: -plan.x * scale, offset_y: -plan.y * scale };
        let canvas = Rect::from_min_size(Pos2::ZERO, vec2((plan.width * scale) as f32, (plan.height * scale) as f32));
        let pen = &mut self.agents.pen;
        let ctx = pen.ctx.get_or_insert_with(|| {
            let c = egui::Context::default();
            crate::theme::install(&c);
            c
        });
        let mut input = egui::RawInput { screen_rect: Some(canvas), ..Default::default() };
        input.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(points);
        ctx.set_zoom_factor(1.0);
        let mut out = ctx.run_ui(input, |ui| {
            let p = ui.painter_at(canvas);
            let place = Place { view, canvas, turned: 0.0, painter: &p, drag: None };
            // a picture laid over the figure is only on the graphics card
            p.extend(overlays::shapes(all.iter().filter(|m| !matches!(m, Mark::Image { .. })), &place));
        });
        for d in out.textures_delta.set.get(&TextureId::default()).into_iter().flatten() {
            let ImageData::Color(new) = &d.image;
            match (d.pos, &mut pen.letters) {
                (Some([x, y]), Some(old)) => {
                    let [w, h] = new.resolution();
                    let [across, down] = old.resolution();
                    for row in 0..h.min(down.saturating_sub(y)) {
                        let n = w.min(across.saturating_sub(x));
                        let at = (y + row) * across + x;
                        old.pixels_mut()[at..at + n].copy_from_slice(&new.pixels()[row * w..row * w + n]);
                    }
                }
                _ => pen.letters = Some(new.as_ref().clone()),
            }
        }
        // all taken: egui asks to be told so
        out.textures_delta.clear();
        let meshes = ctx
            .tessellate(out.shapes, out.pixels_per_point)
            .into_iter()
            .filter_map(|c| match c.primitive {
                Primitive::Mesh(m) => Some((c.clip_rect, m)),
                _ => None,
            })
            .collect();
        Drawn { meshes, letters: pen.letters.clone(), points }
    }
}

fn paint(img: &Raster, plan: &ViewPlan, drawn: Option<&Drawn>) -> Option<String> {
    let (w, h) = (plan.out_width, plan.out_height);
    if w == 0 || h == 0 {
        return None;
    }
    let mut out = figure(img, plan);
    if let Some(d) = drawn {
        for (clip, m) in &d.meshes {
            mesh(&mut out, w, h, *clip, m, d);
        }
    }
    let png = Raster { rgba: out, width: w, height: h }.to_png().ok()?;
    Some(bytes_to_base64(&png))
}

/// The figure alone: whole pixels when enlarged, the mean of what each pixel covers when shrunk.
fn figure(img: &Raster, plan: &ViewPlan) -> Vec<u8> {
    let span = |i: usize, from: f64, len: usize| {
        let a = (from + i as f64 / plan.scale).floor().max(0.0) as usize;
        let b = (from + (i + 1) as f64 / plan.scale).ceil() as usize;
        let a = if plan.scale >= 1.0 { (from + (i as f64 + 0.5) / plan.scale) as usize } else { a }.min(len - 1);
        (a, if plan.scale >= 1.0 { a + 1 } else { b.clamp(a + 1, len) })
    };
    let columns: Vec<_> = (0..plan.out_width).map(|i| span(i, plan.x, img.width)).collect();
    let mut out = Vec::with_capacity(plan.out_width * plan.out_height * 4);
    for j in 0..plan.out_height {
        let (y0, y1) = span(j, plan.y, img.height);
        for &(x0, x1) in &columns {
            let mut sum = [0u32; 4];
            for y in y0..y1 {
                for px in img.rgba[(y * img.width + x0) * 4..(y * img.width + x1) * 4].chunks_exact(4) {
                    let a = u32::from(px[3]);
                    for (s, &c) in sum.iter_mut().zip(&px[..3]) {
                        *s += u32::from(c) * a;
                    }
                    sum[3] += a;
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as u32;
            let a = sum[3].max(1);
            out.extend(sum[..3].iter().map(|s| ((s + a / 2) / a) as u8));
            out.push(((sum[3] + n / 2) / n) as u8);
        }
    }
    out
}

fn mesh(out: &mut [u8], w: usize, h: usize, clip: Rect, m: &Mesh, d: &Drawn) {
    let clip = (clip * d.points).intersect(Rect::from_min_size(Pos2::ZERO, vec2(w as f32, h as f32)));
    for t in m.indices.chunks_exact(3) {
        let v = [m.vertices[t[0] as usize], m.vertices[t[1] as usize], m.vertices[t[2] as usize]];
        triangle(out, w, clip, v, d);
    }
}

/// Every pixel whose middle is in the triangle, laid over what is there. A middle on the edge two triangles share is
/// one of theirs only, so a pale fill shows no seam.
fn triangle(out: &mut [u8], w: usize, clip: Rect, mut v: [Vertex; 3], d: &Drawn) {
    let mut p = v.map(|v| (f64::from(v.pos.x) * f64::from(d.points), f64::from(v.pos.y) * f64::from(d.points)));
    let edge = |a: (f64, f64), b: (f64, f64), c: (f64, f64)| (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
    let mut area = edge(p[0], p[1], p[2]);
    if area < 0.0 {
        p.swap(1, 2);
        v.swap(1, 2);
        area = -area;
    }
    if area.is_nan() || area == 0.0 {
        return;
    }
    let owns = |a: (f64, f64), b: (f64, f64)| (b.1 - a.1) < 0.0 || (b.1 == a.1 && b.0 > a.0);
    let ends = |f: fn(f64, f64) -> f64, s: fn(&(f64, f64)) -> f64| f(f(s(&p[0]), s(&p[1])), s(&p[2]));
    let x0 = (ends(f64::min, |q| q.0) - 0.5).ceil().max(f64::from(clip.min.x).round()) as i64;
    let x1 = (ends(f64::max, |q| q.0) - 0.5).floor().min(f64::from(clip.max.x).round() - 1.0) as i64;
    let y0 = (ends(f64::min, |q| q.1) - 0.5).ceil().max(f64::from(clip.min.y).round()) as i64;
    let y1 = (ends(f64::max, |q| q.1) - 0.5).floor().min(f64::from(clip.max.y).round() - 1.0) as i64;
    let sides = [(p[1], p[2]), (p[2], p[0]), (p[0], p[1])];
    for y in y0..=y1 {
        for x in x0..=x1 {
            let c = (x as f64 + 0.5, y as f64 + 0.5);
            let e = sides.map(|(a, b)| edge(a, b, c));
            if e.iter().zip(&sides).any(|(&e, &(a, b))| e < 0.0 || (e == 0.0 && !owns(a, b))) {
                continue;
            }
            let k = e.map(|e| (e / area) as f32);
            let mix = |f: &dyn Fn(&Vertex) -> f32| f(&v[0]) * k[0] + f(&v[1]) * k[1] + f(&v[2]) * k[2];
            let letter = d.letters.as_ref().map_or([255.0; 4], |l| sample(l, pos2(mix(&|v| v.uv.x), mix(&|v| v.uv.y))));
            let ink: [f32; 4] = std::array::from_fn(|i| mix(&|v| f32::from(v.color[i])) * letter[i] / 255.0);
            let at = (y as usize * w + x as usize) * 4;
            let keep = 1.0 - ink[3] / 255.0;
            for (o, i) in out[at..at + 4].iter_mut().zip(ink) {
                *o = (i + f32::from(*o) * keep).round() as u8;
            }
        }
    }
}

fn sample(img: &ColorImage, uv: Pos2) -> [f32; 4] {
    let [w, h] = img.resolution();
    let (x, y) = (uv.x * w as f32 - 0.5, uv.y * h as f32 - 0.5);
    let (fx, fy) = (x - x.floor(), y - y.floor());
    let at = |dx: i64, dy: i64| {
        let (x, y) = ((x.floor() as i64 + dx).clamp(0, w as i64 - 1), (y.floor() as i64 + dy).clamp(0, h as i64 - 1));
        img.pixels()[y as usize * w + x as usize].to_array().map(f32::from)
    };
    let (a, b, c, d) = (at(0, 0), at(1, 0), at(0, 1), at(1, 1));
    std::array::from_fn(|i| (a[i] * (1.0 - fx) + b[i] * fx) * (1.0 - fy) + (c[i] * (1.0 - fx) + d[i] * fx) * fy)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Color32;

    fn plan(scale: f64, w: usize, h: usize) -> ViewPlan {
        crate::mcp::state::plan_view(w as f64, h as f64, None, Some(scale)).unwrap()
    }

    #[test]
    fn a_pale_square_of_two_triangles_shows_no_seam_and_fills_what_it_covers() {
        let mut m = Mesh::default();
        m.add_colored_rect(Rect::from_min_max(pos2(1.0, 1.0), pos2(5.0, 4.0)), Color32::from_black_alpha(128));
        let d = Drawn { meshes: vec![], letters: None, points: 2.0 };
        let mut out = vec![255u8; 16 * 12 * 4];
        mesh(&mut out, 16, 12, Rect::EVERYTHING, &m, &d);
        for y in 0..12 {
            for x in 0..16 {
                let want = if (2..10).contains(&x) && (2..8).contains(&y) { 127 } else { 255 };
                assert_eq!(out[(y * 16 + x) * 4], want, "({x}, {y})");
            }
        }
    }

    #[test]
    fn enlarged_the_figure_keeps_its_pixels_and_shrunk_it_is_their_mean() {
        let img = Raster { rgba: [[0, 0, 0, 255], [200, 100, 50, 255]].concat(), width: 2, height: 1 };
        let big = figure(&img, &plan(3.0, 2, 1));
        assert_eq!(big.chunks(4).map(|c| c[0]).collect::<Vec<_>>(), [0, 0, 0, 200, 200, 200].repeat(3));
        let small = figure(&img, &ViewPlan { out_width: 1, out_height: 1, ..plan(0.5, 2, 1) });
        assert_eq!(small, [100, 50, 25, 255]);
    }
}
