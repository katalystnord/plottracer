//! Edits of the picture itself (`applyImageEdit`, `applyCrop`, `applyDeskew` in `Workspace.tsx`): rotate, flip, crop,
//! straighten. Every handle, point, rectangle and measurement goes with the picture, and the edit is recorded in
//! the figure's provenance, so a point can always be traced back to the page it came from.

use crate::raster::Raster;
use crate::workspace::Workspace;
use plottracer_core::model::plot_data_format::Json;
use plottracer_engine::image_edit::{apply_image_edit_op, clamp_crop_rect, crop_image, rotate_image_by_angle, straighten_angle_from_points, CropRect, ImageEdit, ImageEditOp, ImageEditResult};
use std::sync::Arc;

/// The Image card's own state.
#[derive(Debug, Clone, Default)]
pub struct ImageEditing {
    /// A rectangle is being drawn, or drawn and waiting for Apply.
    pub crop_armed: bool,
    /// The rectangle drawn, in image pixels.
    pub crop_rect: Option<CropRect>,
    /// The angle the figure is shown at while the slider moves; baked in by Apply.
    pub angle: f64,
    pub folded: bool,
}

impl ImageEditing {
    /// The card is opened or closed: a rectangle not applied and an angle not applied are dropped.
    pub fn abandon(&mut self) {
        self.cancel_crop();
        self.angle = 0.0;
    }

    pub fn cancel_crop(&mut self) {
        self.crop_armed = false;
        self.crop_rect = None;
    }
}

/// One edit as the project file writes it.
fn edit_json(e: &ImageEdit) -> Option<Json> {
    let mut o = Json::obj();
    let (kind, w, h) = match e {
        ImageEdit::Crop { from_width, from_height, .. } => ("crop", from_width, from_height),
        ImageEdit::Op { op, from_width, from_height } => (op.name(), from_width, from_height),
        ImageEdit::Rotate { from_width, from_height, .. } => ("rotate", from_width, from_height),
        ImageEdit::Identity => return None,
    };
    o.set("kind", Json::Str(kind.into()));
    if let ImageEdit::Rotate { deg, .. } = e {
        o.set("deg", Json::Num(*deg));
    }
    o.set("fromWidth", Json::Num(*w));
    o.set("fromHeight", Json::Num(*h));
    if let ImageEdit::Crop { rect: r, .. } = e {
        o.set(
            "rect",
            Json::Obj(vec![("x".into(), Json::Num(r.x)), ("y".into(), Json::Num(r.y)), ("width".into(), Json::Num(r.width)), ("height".into(), Json::Num(r.height))]),
        );
    }
    Some(o)
}

impl Workspace {
    /// Put an edited picture in place of the figure, everything on it carried along, and record the edit. The
    /// caller makes the undo step. `refit` shows the whole of it again, for an edit that changes its size.
    pub fn take_edited_image(&mut self, r: ImageEditResult, refit: bool) {
        let edit = r.edit;
        let map = |x: f64, y: f64| plottracer_engine::image_edit::edit_point_map(&edit, x, y);
        if let Some(j) = edit_json(&edit) {
            self.provenance.edits.get_or_insert_with(Vec::new).push(j);
        }
        // the height first: transforming calibrates again, and a map measures up from the picture's foot
        self.replace_image(Arc::new(Raster { rgba: r.data, width: r.width, height: r.height }), refit);
        self.carry_marks(map);
        let height = r.height as f64;
        self.change_waiting_graphs(|w| {
            w.session.set_image_height(height);
            w.carry_marks(map);
        });
        self.active_point = None;
        // the places to check are image pixels too
        self.extraction.places.clear();
    }

    /// What was read off the picture, moved to where it is now.
    fn carry_marks(&mut self, map: impl Fn(f64, f64) -> (f64, f64) + Copy) {
        let grid_fits = self.heatmap_axis_moved().is_none();
        self.session.transform_all_pixels(map);
        // a cell's typed value is a place on the key, which may be counted from its other end now
        self.heatmap.readings = self.session.get_heatmap_layer().and_then(|l| l.readings.clone()).unwrap_or_default();
        // the axes went with the picture: the grid still fits them, and every cell is read where it is now
        if grid_fits {
            self.stamp_grid();
        }
        self.reread_cells();
        self.measures.transform(map);
    }

    pub fn edit_image(&mut self, op: ImageEditOp) {
        let Some(img) = self.image.clone() else { return };
        self.image_editing.cancel_crop();
        let turned = matches!(op, ImageEditOp::RotateCw | ImageEditOp::RotateCcw);
        self.take_edited_image(apply_image_edit_op(op, &img.rgba, img.width, img.height), turned);
        self.commit();
    }

    pub fn start_crop(&mut self) {
        self.image_editing.crop_armed = true;
        self.image_editing.crop_rect = None;
    }

    /// The rectangle drawn on the figure. One that holds none of it is no rectangle: draw again.
    pub fn crop_drawn(&mut self, rect: CropRect) {
        let Some(img) = &self.image else { return };
        self.image_editing.crop_rect = clamp_crop_rect(&rect, img.width as f64, img.height as f64);
    }

    pub fn apply_crop(&mut self) {
        let (Some(img), Some(rect)) = (self.image.clone(), self.image_editing.crop_rect) else { return };
        self.image_editing.cancel_crop();
        if let Some(r) = crop_image(&img.rgba, img.width, img.height, &rect) {
            self.take_edited_image(r, true);
            self.commit();
        }
    }

    /// Bake the previewed angle into the picture.
    pub fn apply_straighten(&mut self) {
        let deg = std::mem::take(&mut self.image_editing.angle);
        let Some(img) = self.image.clone() else { return };
        if deg == 0.0 {
            return;
        }
        self.take_edited_image(rotate_image_by_angle(&img.rgba, img.width, img.height, deg), true);
        self.commit();
    }

    /// The angle that levels the X axis's two handles; None where the graph has none, or they are not placed.
    pub fn auto_straighten_angle(&self) -> Option<f64> {
        if self.session.get_config().axes_kind.as_str() != "xy" {
            return None;
        }
        let placed = self.session.get_placed_points();
        let (a, b) = (placed.get("x1")?, placed.get("x2")?);
        Some(straighten_angle_from_points((a.px, a.py), (b.px, b.py)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::tests::calibrated;
    use plottracer_engine::tool_mode::ToolMode;

    fn with_point() -> Workspace {
        let mut w = calibrated();
        w.mode = ToolMode::PlacePoint;
        w.canvas_click(200.0, 100.0);
        w.set_mode(ToolMode::Measure);
        w.canvas_click(50.0, 250.0);
        w.canvas_click(350.0, 50.0);
        w
    }

    fn reading(w: &Workspace) -> Vec<String> {
        let d = w.session.get_data_points()[0].data.clone().unwrap();
        vec![format!("{:.6} {:.6}", d[0], d[1]), w.measure_views()[0].value.clone()]
    }

    #[test]
    fn every_edit_keeps_what_was_read_and_is_undone_whole() {
        type Edit = fn(&mut Workspace);
        let edits: [(&str, Edit, (usize, usize)); 6] = [
            ("rotate-cw", |w| w.edit_image(ImageEditOp::RotateCw), (300, 400)),
            ("rotate-ccw", |w| w.edit_image(ImageEditOp::RotateCcw), (300, 400)),
            ("flip-h", |w| w.edit_image(ImageEditOp::FlipH), (400, 300)),
            ("flip-v", |w| w.edit_image(ImageEditOp::FlipV), (400, 300)),
            (
                "crop",
                |w| {
                    w.start_crop();
                    w.crop_drawn(CropRect { x: 20.0, y: 10.0, width: 370.0, height: 280.0 });
                    w.apply_crop();
                },
                (370, 280),
            ),
            (
                "rotate",
                |w| {
                    w.image_editing.angle = 90.0;
                    w.apply_straighten();
                },
                (300, 400),
            ),
        ];
        for (kind, edit, size) in edits {
            let mut w = with_point();
            let before = reading(&w);
            edit(&mut w);
            assert_eq!(reading(&w), before, "{kind}");
            let i = w.image.clone().unwrap();
            assert_eq!((i.width, i.height), size, "{kind}");
            let e = w.provenance.edits.clone().unwrap();
            assert_eq!((e.len(), e[0].get("kind")), (1, Some(&Json::Str(kind.into()))));
            w.undo();
            let i = w.image.clone().unwrap();
            assert_eq!((i.width, i.height, w.provenance.edits.is_none()), (400, 300, true), "{kind}");
            assert_eq!(reading(&w), before, "{kind} undone");
        }
    }

    #[test]
    fn a_crop_is_recorded_as_it_was_made() {
        let mut w = calibrated();
        w.start_crop();
        w.crop_drawn(CropRect { x: -10.0, y: 10.0, width: 100.0, height: 50.0 });
        w.apply_crop();
        let e = w.provenance.edits.unwrap();
        assert_eq!(e[0].get("fromWidth"), Some(&Json::Num(400.0)));
        assert_eq!(e[0].get("rect").and_then(|r| r.get("width")), Some(&Json::Num(90.0)));
    }

    #[test]
    fn a_rectangle_off_the_figure_is_no_crop() {
        let mut w = calibrated();
        w.start_crop();
        w.crop_drawn(CropRect { x: 500.0, y: 0.0, width: 50.0, height: 50.0 });
        assert_eq!(w.image_editing.crop_rect, None);
        w.apply_crop();
        assert!(w.provenance.edits.is_none());
    }

    #[test]
    fn auto_straighten_levels_the_x_axis() {
        let mut w = calibrated();
        w.session.update_calib_point_pixel("x2", 350.0, 280.0);
        let a = w.auto_straighten_angle().unwrap();
        w.image_editing.angle = a;
        w.apply_straighten();
        assert!(w.auto_straighten_angle().unwrap().abs() < 1e-9);
        w.change_type("pie");
        assert_eq!(w.auto_straighten_angle(), None);
    }
}
