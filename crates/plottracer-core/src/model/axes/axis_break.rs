//! An axis that leaves out a stretch: where the break stands, and the scale past it.
//!
//! The axis is calibrated as any other by its first two numbers. The break and two numbers past it follow, so the scale
//! past it is measured too, and may differ. Everything here is in the axis's own coordinate: the value, or its logarithm.

/// How a broken axis is read past its break.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AxisBreak {
    /// Where the break stands, as the scale before it reads there.
    at: f64,
    /// On which side of `at` the scale past the break holds: 1 or -1.
    side: f64,
    /// The scale past it: where one of its numbers stands (as read before it), that number, and what a step is worth.
    from: (f64, f64),
    step: f64,
}

/// Why a break cannot be used.
pub const BREAK_SIDES: &str = "The first two numbers have to stand on one side of the break, and the two past it on the other. Check where the break is marked.";
pub const BREAK_WAY: &str = "The two numbers past the break have to differ, and to run the same way as the first two. Check them.";
pub const BREAK_VALUES: &str = "The break needs two numbers past it, written as the axis's other numbers are.";

impl AxisBreak {
    /// `before`: the first two numbers' coordinates; `at`: the break; `past`: for each of the two numbers past it, where it
    /// stands as the scale before the break reads there, and its own coordinate.
    pub fn new(before: (f64, f64), at: f64, past: [(f64, f64); 2]) -> Result<AxisBreak, &'static str> {
        let [a, b] = past;
        if ![before.0, before.1, at, a.0, a.1, b.0, b.1].iter().all(|v| v.is_finite()) {
            return Err(BREAK_VALUES);
        }
        let side = if a.0 > at { 1.0 } else { -1.0 };
        let on = |v: f64| (v - at) * side;
        if !(on(a.0) > 0.0 && on(b.0) > 0.0 && on(before.0) < 0.0 && on(before.1) < 0.0) {
            return Err(BREAK_SIDES);
        }
        let step = (b.1 - a.1) / (b.0 - a.0);
        if !step.is_finite() || step <= 0.0 || on(at) > (a.1 - at) * side {
            return Err(BREAK_WAY);
        }
        Ok(AxisBreak { at, side, from: a, step })
    }

    /// What the axis reads where the scale before the break would read `u`.
    pub fn read(&self, u: f64) -> f64 {
        if (u - self.at) * self.side > 0.0 { self.from.1 + (u - self.from.0) * self.step } else { u }
    }

    /// Where `w` stands, as the scale before the break reads there; None in the stretch that is left out.
    pub fn place(&self, w: f64) -> Option<f64> {
        if (w - self.at) * self.side <= 0.0 {
            return Some(w);
        }
        let u = self.from.0 + (w - self.from.1) / self.step;
        ((u - self.at) * self.side >= -1e-9 * self.at.abs().max(1.0)).then_some(u)
    }
}
