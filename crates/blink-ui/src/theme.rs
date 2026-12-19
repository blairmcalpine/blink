//! The settings window's look: a neutral dark and light palette, rounded
//! controls, and the platform's UI font.

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontFamily, FontId, FontInsert, FontPriority,
    InsertFontFamily, Margin, Stroke, TextStyle, Theme,
};

/// Corner radius of buttons, fields, and menus.
const CONTROL_RADIUS: u8 = 5;

/// The colors of one theme.
struct Palette {
    dark: bool,
    /// Window background.
    background: Color32,
    /// Menus and tooltips.
    popup: Color32,
    /// Section dividers, menu outlines, and the action bar divider.
    border: Color32,
    /// Buttons, menus, and checkboxes at rest, hovered, and pressed.
    control: [Color32; 3],
    /// Outline of buttons, menus, checkboxes, and text fields.
    control_stroke: Color32,
    /// Text fields.
    field: Color32,
    text: Color32,
    strong_text: Color32,
    weak_text: Color32,
    /// Selected text and menu items, and the filled part of sliders.
    selection: Color32,
    /// Text on [`Self::selection`] and the outline of a focused field.
    selection_stroke: Color32,
    /// The fill and text of the button that confirms the window.
    primary: (Color32, Color32),
    error: Color32,
}

const DARK: Palette = Palette {
    dark: true,
    background: Color32::from_rgb(0x18, 0x18, 0x1A),
    popup: Color32::from_rgb(0x22, 0x22, 0x25),
    border: Color32::from_rgb(0x2C, 0x2C, 0x30),
    control: [
        Color32::from_rgb(0x2A, 0x2A, 0x2E),
        Color32::from_rgb(0x33, 0x33, 0x38),
        Color32::from_rgb(0x3D, 0x3D, 0x43),
    ],
    control_stroke: Color32::from_rgb(0x36, 0x36, 0x3B),
    field: Color32::from_rgb(0x11, 0x11, 0x13),
    text: Color32::from_rgb(0xD4, 0xD4, 0xD8),
    strong_text: Color32::from_rgb(0xF4, 0xF4, 0xF5),
    weak_text: Color32::from_rgb(0x9A, 0x9A, 0xA3),
    selection: Color32::from_rgb(0x52, 0x52, 0x5B),
    selection_stroke: Color32::from_rgb(0xF4, 0xF4, 0xF5),
    primary: (
        Color32::from_rgb(0xEC, 0xEC, 0xEE),
        Color32::from_rgb(0x18, 0x18, 0x1A),
    ),
    error: Color32::from_rgb(0xF8, 0x71, 0x71),
};

const LIGHT: Palette = Palette {
    dark: false,
    background: Color32::from_rgb(0xFA, 0xFA, 0xFA),
    popup: Color32::WHITE,
    border: Color32::from_rgb(0xE4, 0xE4, 0xE7),
    control: [
        Color32::from_rgb(0xEE, 0xEE, 0xF0),
        Color32::from_rgb(0xE4, 0xE4, 0xE7),
        Color32::from_rgb(0xD4, 0xD4, 0xD8),
    ],
    control_stroke: Color32::from_rgb(0xD9, 0xD9, 0xDE),
    field: Color32::WHITE,
    text: Color32::from_rgb(0x27, 0x27, 0x2A),
    strong_text: Color32::from_rgb(0x09, 0x09, 0x0B),
    weak_text: Color32::from_rgb(0x71, 0x71, 0x7A),
    selection: Color32::from_rgb(0xD4, 0xD4, 0xD8),
    selection_stroke: Color32::from_rgb(0x09, 0x09, 0x0B),
    primary: (
        Color32::from_rgb(0x18, 0x18, 0x1B),
        Color32::from_rgb(0xFA, 0xFA, 0xFA),
    ),
    error: Color32::from_rgb(0xDC, 0x26, 0x26),
};

/// Applies the palette, spacing, and text sizes to both themes.
pub(crate) fn apply(ctx: &egui::Context) {
    ctx.style_mut_of(Theme::Dark, |style| restyle(style, &DARK));
    ctx.style_mut_of(Theme::Light, |style| restyle(style, &LIGHT));
}

/// The fill and text color of the current theme's primary button.
pub(crate) const fn primary(visuals: &egui::Visuals) -> (Color32, Color32) {
    if visuals.dark_mode {
        DARK.primary
    } else {
        LIGHT.primary
    }
}

fn restyle(style: &mut egui::Style, palette: &Palette) {
    style.text_styles = [
        (TextStyle::Small, FontId::proportional(11.0)),
        (TextStyle::Body, FontId::proportional(13.0)),
        (TextStyle::Button, FontId::proportional(13.0)),
        (TextStyle::Heading, FontId::proportional(14.0)),
        (TextStyle::Monospace, FontId::monospace(12.5)),
    ]
    .into();

    let spacing = &mut style.spacing;
    spacing.item_spacing = egui::vec2(8.0, 4.0);
    spacing.button_padding = egui::vec2(10.0, 2.0);
    spacing.interact_size.y = 22.0;
    spacing.slider_rail_height = 4.0;
    spacing.icon_spacing = 8.0;
    spacing.combo_width = 120.0;
    spacing.slider_width = 150.0;
    spacing.menu_margin = Margin::same(6);

    let visuals = &mut style.visuals;
    visuals.dark_mode = palette.dark;
    visuals.panel_fill = palette.background;
    visuals.window_fill = palette.popup;
    visuals.window_stroke = Stroke::new(1.0, palette.border);
    visuals.window_corner_radius = CornerRadius::same(8);
    visuals.menu_corner_radius = CornerRadius::same(6);
    visuals.extreme_bg_color = palette.field;
    visuals.text_edit_bg_color = Some(palette.field);
    visuals.faint_bg_color = palette.popup;
    visuals.code_bg_color = palette.control[0];
    visuals.weak_text_color = Some(palette.weak_text);
    visuals.error_fg_color = palette.error;
    visuals.selection.bg_fill = palette.selection;
    visuals.selection.stroke = Stroke::new(1.0, palette.selection_stroke);
    visuals.slider_trailing_fill = true;
    visuals.handle_shape = egui::style::HandleShape::Circle;
    visuals.popup_shadow = egui::Shadow {
        offset: [0, 4],
        blur: 12,
        spread: 0,
        color: Color32::from_black_alpha(if palette.dark { 80 } else { 24 }),
    };

    let radius = CornerRadius::same(CONTROL_RADIUS);
    let widgets = &mut visuals.widgets;
    widgets.noninteractive.bg_fill = palette.background;
    widgets.noninteractive.weak_bg_fill = palette.background;
    widgets.noninteractive.bg_stroke = Stroke::new(1.0, palette.border);
    widgets.noninteractive.fg_stroke = Stroke::new(1.0, palette.text);
    widgets.noninteractive.corner_radius = radius;
    let [rest, hover, press] = palette.control;
    for (state, fill, text) in [
        (&mut widgets.inactive, rest, palette.text),
        (&mut widgets.hovered, hover, palette.strong_text),
        (&mut widgets.active, press, palette.strong_text),
        (&mut widgets.open, hover, palette.strong_text),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(1.0, palette.control_stroke);
        state.fg_stroke = Stroke::new(1.5, text);
        state.corner_radius = radius;
        state.expansion = 0.0;
    }
}

/// Files that may hold the platform's UI font, tried in order.
#[cfg(windows)]
fn font_candidates() -> Vec<std::path::PathBuf> {
    let root = std::env::var_os("SystemRoot").map_or_else(
        || std::path::PathBuf::from(r"C:\Windows"),
        std::path::PathBuf::from,
    );
    vec![root.join(r"Fonts\segoeui.ttf")]
}

/// Files that may hold the platform's UI font, tried in order.
#[cfg(target_os = "macos")]
fn font_candidates() -> Vec<std::path::PathBuf> {
    vec!["/System/Library/Fonts/SFNS.ttf".into()]
}

/// Files that may hold the platform's UI font, tried in order.
#[cfg(not(any(windows, target_os = "macos")))]
const fn font_candidates() -> Vec<std::path::PathBuf> {
    Vec::new()
}

/// Uses the platform's UI font for proportional text when one can be read,
/// keeping egui's bundled font as the fallback for missing glyphs.
pub(crate) fn install_system_font(ctx: &egui::Context) {
    for path in font_candidates() {
        match std::fs::read(&path) {
            Ok(bytes) => {
                ctx.add_font(FontInsert::new(
                    "system-ui",
                    FontData::from_owned(bytes),
                    vec![InsertFontFamily {
                        family: FontFamily::Proportional,
                        priority: FontPriority::Highest,
                    }],
                ));
                return;
            }
            Err(err) => {
                tracing::debug!(path = %path.display(), error = %err, "system UI font unavailable");
            }
        }
    }
}
