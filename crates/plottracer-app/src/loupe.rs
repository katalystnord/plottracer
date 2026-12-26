//! The magnifier beside the pointer and the pixel readout (`Loupe.tsx`). It shows the figure and every mark four
//! times as large, whole pixels kept sharp, so a click is aimed at a pixel and not at a guess.

use crate::overlays::Px;
use crate::theme;
use egui::epaint::{ClippedShape, Primitive, Vertex};
use egui::{pos2, vec2, Align2, Color32, Context, CornerRadius, Id, LayerId, Mesh, Order, Pos2, Rect, Shadow, Shape, Stroke, Vec2};
use plottracer_engine::loupe_position::{position_loupe, AvoidRect, DEFAULT_LOUPE_OFFSET};

const SIZE: f32 = 140.0;
const ZOOM: f32 = 4.0;

/// What the canvas drew, and where on it the magnifier looks.
pub struct Scene {
    pub figure: Vec<Mesh>,
    pub shapes: Vec<Shape>,
    pub at: Pos2,
    pub hover: Px,
    pub canvas: Rect,
}

/// `avoid`: the rail and the open card together, which it moves clear of. `card`: the open card alone; over it there
/// is nothing to magnify.
pub fn show(ctx: &Context, scene: &Scene, avoid: Option<Rect>, card: Option<Rect>, dragging: bool) {
    let c = scene.canvas;
    readout(ctx, scene, avoid);
    if !dragging && card.is_some_and(|r| r.contains(scene.at)) {
        return;
    }
    let local = avoid.map(|r| AvoidRect { left: (r.left() - c.left()) as f64, top: (r.top() - c.top()) as f64, width: r.width() as f64, height: r.height() as f64 });
    let at = scene.at - c.min;
    let p = position_loupe(at.x as f64, at.y as f64, SIZE as f64, SIZE as f64, c.width() as f64, c.height() as f64, DEFAULT_LOUPE_OFFSET, local.as_ref());
    let center = c.min + vec2(p.left as f32, p.top as f32) + Vec2::splat(SIZE / 2.0);
    let r = SIZE / 2.0;

    // over the cards; while a menu or a question is open there is no magnifier
    let painter = ctx.layer_painter(LayerId::new(Order::Foreground, Id::unique("loupe"))).with_clip_rect(c);
    let shadow = Shadow { offset: [0, 4], blur: 16, spread: 0, color: Color32::from_black_alpha(77) };
    painter.add(shadow.as_shape(Rect::from_center_size(center, Vec2::splat(SIZE)), CornerRadius::same(70)));
    painter.circle_filled(center, r, theme::BG_CANVAS);

    let lens = Lens { from: scene.at, center, outline: (0..64).map(|i| center + Vec2::angled(i as f32 / 64.0 * std::f32::consts::TAU) * (r - 1.0)).collect() };
    painter.extend(scene.figure.iter().map(|m| Shape::mesh(lens.magnify(m))));
    let seen = Rect::from_center_size(scene.at, Vec2::splat(SIZE / ZOOM + 4.0));
    let near: Vec<ClippedShape> = scene
        .shapes
        .iter()
        .filter(|s| s.visual_bounding_rect().intersects(seen))
        .map(|s| ClippedShape { clip_rect: seen, shape: s.clone(), transform_after_tessellation: Default::default() })
        .collect();
    for part in ctx.tessellate(near, ctx.pixels_per_point()) {
        if let Primitive::Mesh(m) = part.primitive {
            painter.add(Shape::mesh(lens.magnify(&m)));
        }
    }
    for (color, width) in [(Color32::from_white_alpha(230), 3.0), (theme::OVERLAY_STROKE, 1.5)] {
        let s = Stroke::new(width, color);
        painter.add(crate::overlays::circle_line(center, 12.0, s));
        for d in [vec2(1.0, 0.0), vec2(-1.0, 0.0), vec2(0.0, 1.0), vec2(0.0, -1.0)] {
            painter.line_segment([center + d * 15.0, center + d * 24.0], s);
        }
    }
    painter.circle_stroke(center, r, Stroke::new(2.0, theme::BG_PRIMARY));
}

/// The pixel under the pointer, in the corner no card covers.
fn readout(ctx: &Context, scene: &Scene, avoid: Option<Rect>) {
    let c = scene.canvas;
    let left = Rect::from_min_size(pos2(c.left() + 8.0, c.bottom() - 32.0), vec2(150.0, 24.0));
    let covered = avoid.is_some_and(|a| a.intersects(left));
    let (corner, align) = if covered { (c.right_bottom() - vec2(8.0, 8.0), Align2::RIGHT_BOTTOM) } else { (pos2(c.left() + 8.0, c.bottom() - 8.0), Align2::LEFT_BOTTOM) };
    let p = ctx.layer_painter(LayerId::background()).with_clip_rect(c);
    let ink = Color32::from_rgb(0xcc, 0xcc, 0xcc);
    let g = p.layout_no_wrap(format!("x: {:.1}, y: {:.1}", scene.hover.0, scene.hover.1), theme::font(12.0), ink);
    let box_ = align.anchor_size(corner, g.size() + vec2(12.0, 4.0));
    p.rect_filled(box_, 4.0, Color32::from_black_alpha(128));
    p.galley(box_.min + vec2(6.0, 2.0), g, ink);
}

struct Lens {
    from: Pos2,
    center: Pos2,
    outline: Vec<Pos2>,
}

impl Lens {
    /// The part of a mesh the lens shows, enlarged and cut to its circle.
    fn magnify(&self, m: &Mesh) -> Mesh {
        let mut out = Mesh::with_texture(m.texture_id);
        let r = SIZE / 2.0;
        let big = |i: u32| m.vertices.get(i as usize).map(|v| Vertex { pos: self.center + (v.pos - self.from) * ZOOM, ..*v });
        for t in m.indices.chunks_exact(3) {
            let (Some(a), Some(b), Some(c)) = (big(t[0]), big(t[1]), big(t[2])) else { continue };
            let bounds = Rect::from_points(&[a.pos, b.pos, c.pos]);
            if !bounds.intersects(Rect::from_center_size(self.center, Vec2::splat(SIZE))) {
                continue;
            }
            let base = out.vertices.len() as u32;
            if [a, b, c].iter().all(|v| v.pos.distance(self.center) < r - 2.0) {
                out.vertices.extend([a, b, c]);
                out.indices.extend([base, base + 1, base + 2]);
                continue;
            }
            let cut = self.cut(vec![a, b, c]);
            if cut.len() >= 3 {
                let n = cut.len() as u32;
                out.vertices.extend(cut);
                for i in 1..n - 1 {
                    out.indices.extend([base, base + i, base + i + 1]);
                }
            }
        }
        out
    }

    /// Cut a polygon to the lens's outline, side by side of it.
    fn cut(&self, mut poly: Vec<Vertex>) -> Vec<Vertex> {
        let n = self.outline.len();
        for i in 0..n {
            let (a, b) = (self.outline[i], self.outline[(i + 1) % n]);
            let side = |p: Pos2| (b.x - a.x) as f64 * (p.y - a.y) as f64 - (b.y - a.y) as f64 * (p.x - a.x) as f64;
            let mut next = Vec::with_capacity(poly.len() + 1);
            for (k, v) in poly.iter().enumerate() {
                let w = &poly[(k + 1) % poly.len()];
                let (sv, sw) = (side(v.pos), side(w.pos));
                if sv >= 0.0 {
                    next.push(*v);
                }
                if (sv >= 0.0) != (sw >= 0.0) {
                    next.push(between(v, w, (sv / (sv - sw)) as f32));
                }
            }
            poly = next;
            if poly.len() < 3 {
                return Vec::new();
            }
        }
        poly
    }
}

fn between(a: &Vertex, b: &Vertex, t: f32) -> Vertex {
    Vertex { pos: a.pos.lerp(b.pos, t), uv: a.uv.lerp(b.uv, t), color: a.color.lerp_to_gamma(b.color, t) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lens() -> Lens {
        let center = pos2(500.0, 500.0);
        Lens { from: pos2(100.0, 100.0), center, outline: (0..64).map(|i| center + Vec2::angled(i as f32 / 64.0 * std::f32::consts::TAU) * 69.0).collect() }
    }

    #[test]
    fn a_picture_larger_than_the_lens_fills_it_and_stays_inside() {
        let mut m = Mesh::default();
        m.add_colored_rect(Rect::from_min_max(pos2(0.0, 0.0), pos2(1000.0, 1000.0)), Color32::RED);
        let l = lens();
        let out = l.magnify(&m);
        assert!(!out.indices.is_empty());
        assert!(out.vertices.iter().all(|v| v.pos.distance(l.center) < 69.5));
        let area: f32 = out.indices.chunks_exact(3).map(|t| {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| out.vertices[i as usize].pos);
            ((b - a).x * (c - a).y - (b - a).y * (c - a).x).abs() / 2.0
        }).sum();
        let disc = std::f32::consts::PI * 69.0 * 69.0;
        assert!((area - disc).abs() / disc < 0.01, "{area} of {disc}");
    }

    #[test]
    fn what_is_under_the_pointer_is_at_the_center() {
        let mut m = Mesh::default();
        m.add_colored_rect(Rect::from_center_size(pos2(100.0, 100.0), Vec2::splat(2.0)), Color32::RED);
        let out = lens().magnify(&m);
        assert_eq!(out.calc_bounds(), Rect::from_center_size(pos2(500.0, 500.0), Vec2::splat(8.0)));
    }
}
