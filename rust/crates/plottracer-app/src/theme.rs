//! The app's colors and sizes: `ui/src/theme.ts`, value for value. There is no dark variant, as there.

use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow, Stroke};

pub const BG_PRIMARY: Color32 = Color32::from_rgb(0xff, 0xff, 0xff);
pub const BG_CANVAS: Color32 = Color32::from_rgb(0xf2, 0xf2, 0xf2);
pub const BG_PANEL: Color32 = Color32::from_rgb(0xf5, 0xf6, 0xf7);
pub const SELECTED_ROW: Color32 = Color32::from_rgb(0xdf, 0xf0, 0xf2);
pub const BORDER: Color32 = Color32::from_rgb(0xca, 0xd3, 0xdd);
pub const BORDER_HOVER: Color32 = Color32::from_rgb(0xdd, 0xdd, 0xdd);
pub const TEXT: Color32 = Color32::from_rgb(0x33, 0x33, 0x33);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(0x58, 0x58, 0x58);
pub const TEXT_LEGEND: Color32 = Color32::from_rgb(0x64, 0x64, 0x64);
pub const PRIMARY: Color32 = Color32::from_rgb(0x16, 0x77, 0x82);
pub const PRIMARY_HOVER: Color32 = Color32::from_rgb(0x00, 0x67, 0x75);
pub const PRIMARY_CLICKED: Color32 = Color32::from_rgb(0x4f, 0xb3, 0xbf);
pub const ICON: Color32 = Color32::from_rgb(0x52, 0x52, 0x52);
pub const ERROR: Color32 = Color32::from_rgb(0xf4, 0x07, 0x24);
pub const SUGGESTED: Color32 = Color32::from_rgb(0x2e, 0x7d, 0x32);
/// The data area's outline is the app's one green.
pub const DATA_AREA: Color32 = SUGGESTED;
pub const OVERLAY_STROKE: Color32 = Color32::from_rgb(0x26, 0x26, 0x26);
pub const CAP_STROKE: Color32 = Color32::BLACK;
/// The string form, for the engine's marker builders.
pub const PENDING_MARKER_FILL: &str = "#ffffff";

pub const SMALL: f32 = 11.0;
pub const REGULAR: f32 = 13.0;
pub const RADIUS: CornerRadius = CornerRadius::same(6);

/// The bold family: the interface's headings and names.
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

pub fn font(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn card_shadow() -> Shadow {
    Shadow { offset: [0, 2], blur: 8, spread: 0, color: Color32::from_rgba_unmultiplied(103, 104, 132, 56) }
}

/// A top bar group: a white card with a soft shadow.
pub fn group_frame() -> egui::Frame {
    egui::Frame::new().fill(BG_PRIMARY).corner_radius(RADIUS).inner_margin(Margin::same(2)).shadow(Shadow {
        offset: [0, 1],
        blur: 3,
        spread: 0,
        color: Color32::from_rgba_unmultiplied(103, 104, 132, 41),
    })
}

/// A card floating over the canvas: solid while it is the working surface, glass once it only reports.
/// The web app blurs what is behind its glass; egui cannot, so hardly anything may show through or text runs into text.
pub fn floating_card(glass: bool) -> egui::Frame {
    let fill = if glass { Color32::from_rgba_unmultiplied(255, 255, 255, 248) } else { BG_PRIMARY };
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(10, 5))
        .shadow(card_shadow())
}

/// "#rrggbb", the engine's color form. Anything else is the overlay's own dark, never a panic.
pub fn hex(s: &str) -> Color32 {
    let h = s.trim_start_matches('#');
    match (h.len(), u32::from_str_radix(h, 16)) {
        (6, Ok(v)) => Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8),
        (3, Ok(v)) => {
            let d = |n: u32| ((v >> n) & 0xf) as u8 * 17;
            Color32::from_rgb(d(8), d(4), d(0))
        }
        _ => css_rgb(s).unwrap_or(OVERLAY_STROKE),
    }
}

fn css_rgb(s: &str) -> Option<Color32> {
    let inner = s.trim().strip_prefix("rgb(")?.strip_suffix(')')?;
    let v: Vec<u8> = inner.split(',').filter_map(|p| p.trim().parse::<f64>().ok()).map(|x| x.round() as u8).collect();
    (v.len() == 3).then(|| Color32::from_rgb(v[0], v[1], v[2]))
}

pub fn rgb(c: [f64; 3]) -> Color32 {
    Color32::from_rgb(c[0].round() as u8, c[1].round() as u8, c[2].round() as u8)
}

/// The system's interface font, as `system-ui` gives the web app; egui's own where none is found.
fn system_fonts() -> Option<(Vec<u8>, Vec<u8>)> {
    const PAIRS: [(&str, &str); 4] = [
        ("/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf", "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf"),
        ("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"),
        ("C:\\Windows\\Fonts\\segoeui.ttf", "C:\\Windows\\Fonts\\segoeuib.ttf"),
        ("/System/Library/Fonts/Supplemental/Arial.ttf", "/System/Library/Fonts/Supplemental/Arial Bold.ttf"),
    ];
    PAIRS.iter().find_map(|(r, b)| Some((std::fs::read(r).ok()?, std::fs::read(b).ok()?)))
}

const SYMBOL_FONTS: [&str; 3] =
    ["/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", "C:\\Windows\\Fonts\\seguisym.ttf", "/System/Library/Fonts/Apple Symbols.ttf"];

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let fallbacks = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut bold_family = fallbacks.clone();
    if let Some((regular, strong)) = system_fonts() {
        fonts.font_data.insert("ui".into(), std::sync::Arc::new(FontData::from_owned(regular)));
        fonts.font_data.insert("ui-bold".into(), std::sync::Arc::new(FontData::from_owned(strong)));
        fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "ui".into());
        bold_family.insert(0, "ui-bold".into());
    }
    // check marks and arrows, which the interface font can lack
    if let Some(symbols) = SYMBOL_FONTS.iter().find_map(|p| std::fs::read(p).ok()) {
        fonts.font_data.insert("symbols".into(), std::sync::Arc::new(FontData::from_owned(symbols)));
        fonts.families.entry(FontFamily::Proportional).or_default().push("symbols".into());
        bold_family.push("symbols".into());
    }
    fonts.families.insert(FontFamily::Name("bold".into()), bold_family);
    ctx.set_fonts(fonts);

    ctx.set_theme(egui::Theme::Light);
    ctx.all_styles_mut(|s| {
        for (style, id) in s.text_styles.iter_mut() {
            if !matches!(style, egui::TextStyle::Monospace) {
                *id = font(if matches!(style, egui::TextStyle::Small) { SMALL } else { REGULAR });
            }
        }
        s.visuals = egui::Visuals::light();
        s.visuals.override_text_color = None;
        s.visuals.panel_fill = BG_PANEL;
        s.visuals.window_fill = BG_PRIMARY;
        s.visuals.extreme_bg_color = BG_PRIMARY;
        s.visuals.selection.bg_fill = SELECTED_ROW;
        s.visuals.selection.stroke = Stroke::new(1.0, PRIMARY);
        s.visuals.hyperlink_color = PRIMARY;
        let w = &mut s.visuals.widgets;
        w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
        w.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
        for (state, fill) in [(&mut w.inactive, BG_PRIMARY), (&mut w.hovered, BG_CANVAS), (&mut w.active, BORDER), (&mut w.open, BG_CANVAS)] {
            state.fg_stroke = Stroke::new(1.0, TEXT);
            state.bg_stroke = Stroke::new(1.0, BORDER);
            state.weak_bg_fill = fill;
            state.bg_fill = fill;
            state.corner_radius = CornerRadius::same(4);
            state.expansion = 0.0;
        }
        s.interaction.tooltip_delay = 0.4;
        s.spacing.button_padding = egui::vec2(8.0, 3.0);
    });
    // a press that moves this far is a drag, as the engine's own rule has it
    ctx.options_mut(|o| o.input_options.max_click_dist = plottracer_engine::canvas_view::CLICK_DRAG_THRESHOLD_PX as f32);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_engines_color_strings_become_colors() {
        assert_eq!(hex("#167782"), PRIMARY);
        assert_eq!(hex("#fff"), Color32::WHITE);
        assert_eq!(hex("rgb(31, 119, 180)"), Color32::from_rgb(31, 119, 180));
        assert_eq!(hex("nonsense"), OVERLAY_STROKE);
    }
}
