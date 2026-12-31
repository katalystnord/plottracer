//! The axes of a spider chart, placed from what was read. Cases: docs/v3.8-autotrace-cases.md.

use crate::workspace::Workspace;
use plottracer_core::model::math_functions::js;
use plottracer_engine::spider_read::SpiderRead;

const NOT_FOUND: &str = "No spider chart was found: nothing on this figure repeats around a center with a name at the end of each axis. Click its center, then a point of known value on each axis.";

impl Workspace {
    pub(crate) fn is_spider(&self) -> bool {
        self.config_id == "spider"
    }

    /// The center and a point on every axis, as clicks and typed values would place them: one press is one undo step.
    pub(crate) fn place_spider(&mut self, read: Option<&SpiderRead>) {
        let Some(read) = read else {
            self.calib.refusal = Some(NOT_FOUND.into());
            return;
        };
        self.calib.refusal = None;
        let keys = |w: &Workspace| -> Vec<String> { w.session.get_steps().into_iter().map(|s| s.key).collect() };
        let n = read.axes.len();
        // placing the center first takes the calibration away, so that the number of axes can change
        let center = keys(self)[0].clone();
        if let Some(v) = read.center {
            self.place_values(&center, read.x, read.y, &[js::number_to_string(v)]);
        }
        while self.session.get_repeat_count() < n && self.session.add_repeat() {}
        while self.session.get_repeat_count() > n && self.session.remove_repeat() {}
        if read.center.is_none() {
            self.calib.refusal = Some(format!("{n} axes were found, but not their numbers. Click the center, then a point of known value on each axis."));
            return;
        }
        for (i, (key, axis)) in keys(self)[1..].iter().zip(&read.axes).enumerate() {
            let Some(v) = axis.value else { continue };
            let (x, y) = read.along(i, axis.at);
            self.place_values(key, x, y, &[js::number_to_string(v), axis.name.clone().unwrap_or_default()]);
        }
        let named = read.axes.iter().filter(|a| a.name.is_some()).count();
        let names = if named == n { "the names".to_string() } else { format!("the names, {named} of {n} read,") };
        self.notice = Some(format!("{n} axes. Check the center, the values and {names} against the figure."));
    }
}
