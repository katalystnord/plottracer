//! The app's colors and sizes: `ui/src/theme.ts`, value for value. There is no dark variant, as there.

use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow, Stroke};

pub const BG_PRIMARY: Color32 = Color32::from_rgb(0xff, 0xff, 0xff);
pub const BG_CANVAS: Color32 = Color32::from_rgb(0xf2, 0xf2, 0xf2);
pub const BG_PANEL: Color32 = Color32::from_rgb(0xf5, 0xf6, 0xf7);
pub const SELECTED_ROW: Color32 = Color32::from_rgb(0xdf, 0xf0, 0xf2);
pub const BORDER: Color32 = Color32::from_rgb(0xca, 0xd3, 0xdd);
/// The browser's own plain button and the edge of its fields, which today's app leaves as they are.
pub const BUTTON: Color32 = Color32::from_rgb(0xef, 0xef, 0xef);
pub const BUTTON_HOVER: Color32 = Color32::from_rgb(0xe5, 0xe5, 0xe5);
pub const BUTTON_DOWN: Color32 = Color32::from_rgb(0xf5, 0xf5, 0xf5);
/// A button that has the app read the figure by itself (`.auto-button` in `ui/index.html`): the tint is the selected
/// row's, the edge `PRIMARY`.
pub const AUTO_BUTTON: Color32 = SELECTED_ROW;
pub const AUTO_BUTTON_HOVER: Color32 = Color32::from_rgb(0xcb, 0xe6, 0xe9);
pub const AUTO_BUTTON_DOWN: Color32 = Color32::from_rgb(0xb7, 0xdc, 0xe0);
pub const CONTROL_EDGE: Color32 = Color32::from_rgb(0x76, 0x76, 0x76);
pub const CONTROL_EDGE_HOVER: Color32 = Color32::from_rgb(0x4f, 0x4f, 0x4f);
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

thread_local! {
    /// The width of a thin line: one pixel of the screen, whole and sharp, as the browser draws "1px". One point is one
    /// and a half pixels on a screen at 150%, and is drawn as two washed-out ones.
    /// Of the window this thread draws: two windows on two screens do not set each other's.
    static LINE: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
}

fn line_width() -> f32 {
    LINE.get()
}

/// How many whole pixels "1px" is on a screen of this scale, in points.
fn whole_pixels(scale: f32) -> f32 {
    scale.floor().max(1.0) / scale
}

/// A thin line of the interface.
pub fn line(color: impl Into<Color32>) -> Stroke {
    Stroke::new(line_width(), color)
}

/// Follow the scale of the screen the window is on.
pub fn follow_scale(ctx: &egui::Context) {
    let width = whole_pixels(ctx.pixels_per_point());
    if width == line_width() && ctx.global_style().visuals.widgets.inactive.bg_stroke.width == width {
        return;
    }
    LINE.set(width);
    ctx.all_styles_mut(|s| {
        let w = &mut s.visuals.widgets;
        for state in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
            state.bg_stroke.width = width;
        }
    });
}

/// The line between two panels, on whole pixels: along the left, top or bottom edge of `panel`, inside it.
pub fn panel_edge(ui: &egui::Ui, panel: egui::Rect, side: egui::Align2) {
    let scale = ui.ctx().pixels_per_point();
    let snap = |v: f32| (v * scale).round() / scale;
    let (mut r, w) = (panel, whole_pixels(scale));
    if side == egui::Align2::LEFT_CENTER {
        (r.min.x, r.max.x) = (snap(r.min.x), snap(r.min.x) + w);
    } else if side == egui::Align2::CENTER_TOP {
        (r.min.y, r.max.y) = (snap(r.min.y), snap(r.min.y) + w);
    } else {
        (r.min.y, r.max.y) = (snap(r.max.y) - w, snap(r.max.y));
    }
    ui.painter().rect_filled(r, 0.0, BORDER);
}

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
        .stroke(line(BORDER))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(10, 5))
        .shadow(card_shadow())
}

/// A question over the window.
pub fn question_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(BG_PRIMARY)
        .stroke(line(BORDER))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(24))
        .shadow(Shadow { offset: [0, 6], blur: 24, spread: 0, color: Color32::from_black_alpha(60) })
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

/// The interface font's regular and bold.
type Pair = (FontData, FontData);

/// A font at one weight. A variable font holds them all in one file and is told which; others take no notice.
#[cfg(not(target_arch = "wasm32"))]
fn weighted(bytes: Vec<u8>, index: u32, weight: f32) -> FontData {
    let mut font = FontData::from_owned(bytes);
    font.index = index;
    font.tweak.coords = egui::epaint::text::VariationCoords::new([(b"wght", weight)]);
    font
}

/// The font the person chose for their desktop, as `system-ui` gives the web app.
#[cfg(target_os = "linux")]
fn desktop_fonts() -> Option<Pair> {
    let said = |program: &str, args: &[&str]| {
        let out = std::process::Command::new(program).args(args).stderr(std::process::Stdio::null()).output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
    };
    let chosen = said("gsettings", &["get", "org.gnome.desktop.interface", "font-name"]);
    let family = chosen.as_deref().and_then(family_of).unwrap_or_else(|| "system-ui".into());
    let find = |style: &str, weight: f32| {
        let answer = said("fc-match", &["-f", "%{file}|%{index}", &format!("{family}:{style}")])?;
        let (file, index) = found_font(&answer)?;
        Some(weighted(std::fs::read(file).ok()?, index, weight))
    };
    Some((find("regular", 400.0)?, find("bold", 700.0)?))
}

#[cfg(not(target_os = "linux"))]
fn desktop_fonts() -> Option<Pair> {
    None
}

/// "'Ubuntu Sans 11'" names the family Ubuntu Sans. What fontconfig would read as more than a name is left out.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn family_of(setting: &str) -> Option<String> {
    let name = setting.trim().trim_matches(['\'', '"']);
    let name = name.rsplit_once(' ').filter(|(_, size)| size.parse::<f32>().is_ok()).map_or(name, |(n, _)| n);
    let name = name.replace([':', '-', ',', '\\'], " ");
    (!name.trim().is_empty()).then(|| name.trim().to_string())
}

/// "file|index": the low half of the index is the face, the high half one of its named weights.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn found_font(answer: &str) -> Option<(&str, u32)> {
    let (file, index) = answer.rsplit_once('|')?;
    let known = [".ttf", ".otf", ".ttc"].iter().any(|e| file.to_ascii_lowercase().ends_with(e));
    known.then_some((file, index.parse::<u32>().ok()? & 0xffff))
}

/// A browser gives a program no fonts: the web version brings its own (SIL Open Font License, `rust/web/fonts`).
#[cfg(target_arch = "wasm32")]
fn system_fonts() -> Option<Pair> {
    let font = |b: &[u8]| FontData::from_owned(b.to_vec());
    Some((font(include_bytes!("../../../web/fonts/NotoSans-Regular.ttf")), font(include_bytes!("../../../web/fonts/NotoSans-Bold.ttf"))))
}

/// The usual fonts by their places, where the desktop does not say; egui's own where none is found.
#[cfg(not(target_arch = "wasm32"))]
fn system_fonts() -> Option<Pair> {
    const PAIRS: [(&str, &str); 4] = [
        ("/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf", "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf"),
        ("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"),
        ("C:\\Windows\\Fonts\\segoeui.ttf", "C:\\Windows\\Fonts\\segoeuib.ttf"),
        ("/System/Library/Fonts/Supplemental/Arial.ttf", "/System/Library/Fonts/Supplemental/Arial Bold.ttf"),
    ];
    PAIRS.iter().find_map(|(r, b)| Some((weighted(std::fs::read(r).ok()?, 0, 400.0), weighted(std::fs::read(b).ok()?, 0, 700.0))))
}

const SYMBOL_FONTS: [&str; 3] =
    ["/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", "C:\\Windows\\Fonts\\seguisym.ttf", "/System/Library/Fonts/Apple Symbols.ttf"];

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let fallbacks = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut bold_family = fallbacks.clone();
    if let Some((regular, strong)) = desktop_fonts().or_else(system_fonts) {
        fonts.font_data.insert("ui".into(), std::sync::Arc::new(regular));
        fonts.font_data.insert("ui-bold".into(), std::sync::Arc::new(strong));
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
        for (state, fill, edge) in [
            (&mut w.inactive, BUTTON, CONTROL_EDGE),
            (&mut w.hovered, BUTTON_HOVER, CONTROL_EDGE_HOVER),
            (&mut w.active, BUTTON_DOWN, CONTROL_EDGE),
            (&mut w.open, BUTTON, CONTROL_EDGE),
        ] {
            state.fg_stroke = Stroke::new(1.0, TEXT);
            state.bg_stroke = Stroke::new(1.0, edge);
            state.weak_bg_fill = fill;
            state.bg_fill = fill;
            state.corner_radius = CornerRadius::same(3);
            state.expansion = 0.0;
        }
        s.interaction.tooltip_delay = 0.4;
        s.spacing.button_padding = egui::vec2(8.0, 3.0);
    });
    // a press that moves this far is a drag, as the engine's own rule has it
    ctx.options_mut(|o| {
        o.input_options.max_click_dist = plottracer_engine::canvas_view::CLICK_DRAG_THRESHOLD_PX as f32;
        // as everywhere else: a press outside a text field leaves it. On the click's release, Undo came before what was
        // typed, and a drag on the figure left the keyboard in the field
        o.input_options.surrender_focus_on = egui::SurrenderFocusOn::Presses;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thin_line_is_a_whole_number_of_pixels() {
        for (scale, pixels) in [(1.0, 1.0), (1.25, 1.0), (1.5, 1.0), (2.0, 2.0), (2.5, 2.0), (0.8, 1.0)] {
            assert!((whole_pixels(scale) * scale - pixels).abs() < 1e-5, "{scale}");
        }
    }

    #[test]
    fn the_desktops_font_is_read_from_what_it_says() {
        assert_eq!(family_of("'Ubuntu Sans 11'\n").as_deref(), Some("Ubuntu Sans"));
        assert_eq!(family_of("'Source Sans 3'").as_deref(), Some("Source Sans"), "a name ending in a number loses it: fontconfig finds the nearest");
        assert_eq!((family_of("''"), family_of("'A:file=/x 10'").as_deref()), (None, Some("A file=/x")));
        assert_eq!(found_font("/f/Ubuntu[wdth,wght].ttf|458752"), Some(("/f/Ubuntu[wdth,wght].ttf", 0)));
        assert_eq!(found_font("/f/Noto.ttc|2"), Some(("/f/Noto.ttc", 2)));
        assert_eq!((found_font("/f/old.pfb|0"), found_font("")), (None, None));
    }


    #[test]
    fn the_engines_color_strings_become_colors() {
        assert_eq!(hex("#167782"), PRIMARY);
        assert_eq!(hex("#fff"), Color32::WHITE);
        assert_eq!(hex("rgb(31, 119, 180)"), Color32::from_rgb(31, 119, 180));
        assert_eq!(hex("nonsense"), OVERLAY_STROKE);
    }
}
