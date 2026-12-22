//! Rust port of `engine/heatmapRefusals.ts`: what we say when a color key cannot be read, once, for every door
//! that says it. A refusal is the only thing the user gets instead of the number, so its words must not depend on
//! which guard fired. No version numbers: a sentence naming a release is wrong from the next tag on. The two doors
//! for a banded key share the FACT but not the remedy, which belongs to the door.

use plottracer_core::algorithms::color_bar::ColorBarRefusal;

/// A key the sampler measured as discrete bands: says why, and what the invented number would have cost.
pub const DISCRETE_KEY_REFUSAL: &str = "This colour key is drawn as a few discrete bands rather than a continuous ramp, so a cell\u{2019}s colour identifies a BAND - a range - and not a value. PlotTracer will not report a number the figure does not contain: read these cells against the key by eye, or trace a figure whose key is a continuous ramp.";

/// The same fact where the user DECLARED the key banded; its remedy is to untick the option.
pub const DECLARED_CATEGORY_KEY_REFUSAL: &str = "The colour key is set to Categories, so a cell\u{2019}s colour identifies a BAND - a range - and not a value, and PlotTracer will not report a number the figure does not contain. If this key really is a continuous ramp, set it back to Values; if it genuinely is banded, read these cells against the key by eye.";

/// The key's two ends too close together to read a ramp between them.
pub const STRIP_NOT_A_LINE_REFUSAL: &str = "The colour key\u{2019}s two ends are too close together to read a ramp between them - click where the coloured strip begins and where it ends, along its length, not across its width.";

/// The sentence for every way sampling the key can refuse.
pub fn strip_refusal_sentence(reason: ColorBarRefusal) -> &'static str {
    match reason {
        ColorBarRefusal::NotALine => STRIP_NOT_A_LINE_REFUSAL,
        ColorBarRefusal::OffImage => "The colour key\u{2019}s ends must both be on the image.",
        ColorBarRefusal::NoPixels => "Nothing was found along the colour key - the strip is fully transparent there.",
        ColorBarRefusal::NoRamp => "The colour key reads as one flat colour, so every cell would come out the same. Click along the strip\u{2019}s LENGTH rather than across its width.",
        ColorBarRefusal::Discrete => DISCRETE_KEY_REFUSAL,
    }
}
