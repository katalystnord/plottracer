//! The ring at the end of the bottom bar (`StatusRing.tsx`): always there, without a word beside it, and running only
//! while something long does. When it runs and stops is the engine's `work_register`; here is what it is told.

use crate::app::PlotTracerApp;
use crate::theme;
use egui::{pos2, vec2, Sense, Stroke, Ui};
use plottracer_engine::work_register::{WorkId, WorkRegister};
use std::cell::Cell;
use std::f32::consts::{FRAC_PI_2, TAU};
use std::rc::Rc;

/// How far a piece of work is: done, of how many.
pub type Share = (usize, usize);

pub struct StatusRing {
    register: WorkRegister,
    now: Rc<Cell<f64>>,
    /// When the register wants to be looked at again, in ms from now.
    wake: Rc<Cell<Option<f64>>>,
    running: Vec<(&'static str, Option<usize>, WorkId)>,
}

impl Default for StatusRing {
    fn default() -> Self {
        let now = Rc::new(Cell::new(0.0));
        let wake = Rc::new(Cell::new(None));
        let (n, w) = (now.clone(), wake.clone());
        StatusRing { register: WorkRegister::new(Box::new(move || n.get()), Box::new(move |ms| w.set(Some(ms)))), now, wake, running: Vec::new() }
    }
}

impl StatusRing {
    /// What is under way now: each piece of work by name, with its share when it knows its total.
    fn follow(&mut self, now_ms: f64, under_way: &[(&'static str, Option<Share>)]) {
        self.now.set(now_ms);
        let total = |s: &Option<Share>| s.map(|s| s.1);
        let register = &mut self.register;
        self.running.retain(|(name, of, id)| {
            let on = under_way.iter().any(|(n, s)| n == name && total(s) == *of);
            if !on {
                register.end(*id);
            }
            on
        });
        for (name, share) in under_way {
            let known = self.running.iter().find(|r| r.0 == *name).map(|r| r.2);
            let id = known.unwrap_or_else(|| {
                let id = self.register.start(total(share).map(|t| t as f64));
                self.running.push((name, total(share), id));
                id
            });
            if let Some((done, _)) = share {
                self.register.progress(id, *done as f64);
            }
        }
    }

    /// None standing still; else the share done, when it is known.
    fn view(&mut self) -> Option<Option<f32>> {
        self.register.view().map(|v| v.total.filter(|t| *t > 0.0).map(|t| (v.done.unwrap_or(0.0) / t).clamp(0.0, 1.0) as f32))
    }
}

impl PlotTracerApp {
    pub(crate) fn status_ring(&mut self, ui: &mut Ui) {
        let mut under_way = Vec::new();
        if self.w.extraction.busy() {
            under_way.push(("run", self.w.extraction.share()));
        }
        if self.auto_axes.reading() {
            under_way.push(("axes", None));
        }
        let time = ui.input(|i| i.time);
        self.status_ring.follow(time * 1000.0, &under_way);
        if let Some(ms) = self.status_ring.wake.take() {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(ms / 1000.0));
        }
        let view = self.status_ring.view();
        let (rect, r) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Status, true, if view.is_some() { "Working" } else { "Idle" }));
        let (c, radius) = (rect.center(), 6.0 * 14.0 / 16.0);
        let stroke = Stroke::new(1.75, theme::PRIMARY);
        ui.painter().circle_stroke(c, radius, Stroke::new(1.75, theme::PRIMARY.gamma_multiply(0.25)));
        let Some(share) = view else { return };
        let (from, sweep) = match share {
            Some(s) => (-FRAC_PI_2, s * TAU),
            None => ((time / 0.9 * f64::from(TAU)) as f32 - FRAC_PI_2, FRAC_PI_2),
        };
        let arc = (0..=24).map(|i| from + sweep * i as f32 / 24.0).map(|a| pos2(c.x + radius * a.cos(), c.y + radius * a.sin()));
        ui.painter().add(egui::Shape::line(arc.collect(), stroke));
        if share.is_none() {
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ring_runs_after_a_quarter_second_and_fills_by_share() {
        let mut r = StatusRing::default();
        r.follow(0.0, &[("run", None)]);
        assert_eq!(r.view(), None);
        r.follow(300.0, &[("run", None)]);
        assert_eq!(r.view(), Some(None));
        r.follow(320.0, &[("run", Some((1, 4)))]);
        assert_eq!(r.view(), Some(Some(0.25)));
        r.follow(340.0, &[("run", Some((3, 4)))]);
        assert_eq!(r.view(), Some(Some(0.75)));
        r.follow(400.0, &[]);
        assert!(r.view().is_some(), "work that follows at once is the same period");
        r.follow(600.0, &[]);
        assert_eq!(r.view(), None);
    }
}
