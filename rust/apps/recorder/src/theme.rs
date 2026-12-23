//! Shared visual language for the recorder desktop app.

use eframe::egui::{
    self, Button, Color32, FontData, FontDefinitions, FontFamily, FontId, Pos2, Response, RichText,
    Rounding, Sense, Stroke, TextStyle, Ui, Vec2,
};

pub const BG: Color32 = Color32::from_rgb(243, 247, 251);
pub const SURFACE: Color32 = Color32::from_rgb(255, 255, 255);
pub const SURFACE_ALT: Color32 = Color32::from_rgb(248, 250, 252);
pub const TEXT: Color32 = Color32::from_rgb(15, 23, 42);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(51, 65, 85);
pub const MUTED: Color32 = Color32::from_rgb(100, 116, 139);
pub const FAINT: Color32 = Color32::from_rgb(148, 163, 184);
pub const BORDER: Color32 = Color32::from_rgb(226, 232, 240);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(203, 213, 225);
pub const ACCENT: Color32 = Color32::from_rgb(8, 125, 255);
pub const ACCENT_DARK: Color32 = Color32::from_rgb(6, 101, 214);
pub const ACCENT_SOFT: Color32 = Color32::from_rgb(232, 243, 255);
pub const SUCCESS: Color32 = Color32::from_rgb(21, 128, 61);
pub const SUCCESS_BG: Color32 = Color32::from_rgb(236, 253, 243);
pub const SUCCESS_BORDER: Color32 = Color32::from_rgb(167, 227, 190);
pub const WARNING: Color32 = Color32::from_rgb(180, 83, 9);
pub const WARNING_BG: Color32 = Color32::from_rgb(255, 247, 230);
pub const DANGER: Color32 = Color32::from_rgb(220, 38, 38);
pub const DANGER_BG: Color32 = Color32::from_rgb(254, 242, 242);
pub const DANGER_BORDER: Color32 = Color32::from_rgb(252, 165, 165);
pub const SELECTED: Color32 = Color32::from_rgb(234, 243, 255);
pub const TODAY: Color32 = Color32::from_rgb(8, 125, 255);

pub fn parse_hex(hex: &str) -> Color32 {
    let value = hex.trim().trim_start_matches('#');
    if value.len() == 6 {
        if let Ok(number) = u32::from_str_radix(value, 16) {
            return Color32::from_rgb(
                ((number >> 16) & 0xff) as u8,
                ((number >> 8) & 0xff) as u8,
                (number & 0xff) as u8,
            );
        }
    }
    ACCENT
}

pub fn bold_family() -> FontFamily {
    FontFamily::Name("westplan-bold".into())
}

pub fn font(size: f32, bold: bool) -> FontId {
    if bold {
        FontId::new(size, bold_family())
    } else {
        FontId::new(size, FontFamily::Proportional)
    }
}

pub fn rich_bold(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text).font(font(size, true)).color(color)
}

pub fn rich(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text).font(font(size, false)).color(color)
}

fn read_system_font(fonts_dir: &std::path::Path, names: &[&str]) -> Option<Vec<u8>> {
    for name in names {
        let path = fonts_dir.join(name);
        if let Ok(bytes) = std::fs::read(&path) {
            if !bytes.is_empty() {
                return Some(bytes);
            }
        }
    }
    None
}

/// Install Microsoft YaHei (regular and bold) with the default egui fonts kept
/// as fallback. Missing system fonts are handled gracefully.
pub fn install_fonts(ctx: &egui::Context) {
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".to_string());
    let fonts_dir = std::path::Path::new(&windir).join("Fonts");
    let regular = read_system_font(&fonts_dir, &["msyh.ttc", "msyh.ttf", "simsun.ttc"])
        .or_else(|| read_system_font(&fonts_dir, &["segoeui.ttf"]));
    let bold = read_system_font(&fonts_dir, &["msyhbd.ttc", "msyhbd.ttf", "simsunb.ttf"])
        .or_else(|| regular.clone());
    let Some(regular) = regular else {
        return;
    };
    let bold = bold.unwrap_or_else(|| regular.clone());

    let mut definitions = FontDefinitions::default();
    definitions.font_data.insert(
        "westplan-regular".to_string(),
        FontData::from_owned(regular),
    );
    definitions
        .font_data
        .insert("westplan-bold".to_string(), FontData::from_owned(bold));
    definitions
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "westplan-regular".to_string());
    definitions
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(1, "westplan-bold".to_string());
    definitions.families.insert(
        bold_family(),
        vec!["westplan-bold".to_string(), "westplan-regular".to_string()],
    );
    definitions
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .push("westplan-regular".to_string());
    ctx.set_fonts(definitions);
}

pub fn apply_style(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style
        .text_styles
        .insert(TextStyle::Body, FontId::new(14.0, FontFamily::Proportional));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::new(14.0, bold_family()));
    style.text_styles.insert(
        TextStyle::Small,
        FontId::new(12.0, FontFamily::Proportional),
    );
    style
        .text_styles
        .insert(TextStyle::Heading, FontId::new(24.0, bold_family()));
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(13.0, FontFamily::Monospace),
    );

    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(12.0, 6.0);
    style.spacing.interact_size = Vec2::new(40.0, 34.0);
    style.spacing.combo_width = 140.0;
    style.spacing.menu_margin = egui::Margin::same(8.0);
    style.spacing.window_margin = egui::Margin::same(16.0);
    style.spacing.scroll.bar_width = 9.0;
    style.spacing.scroll.floating = false;

    let mut visuals = egui::Visuals::light();
    visuals.panel_fill = BG;
    visuals.window_fill = SURFACE;
    visuals.extreme_bg_color = SURFACE_ALT;
    visuals.faint_bg_color = SURFACE_ALT;
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.override_text_color = Some(TEXT);
    visuals.hyperlink_color = ACCENT;
    visuals.warn_fg_color = WARNING;
    visuals.error_fg_color = DANGER;
    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(8, 125, 255, 86);
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.noninteractive.bg_fill = SURFACE_ALT;
    visuals.widgets.noninteractive.weak_bg_fill = SURFACE_ALT;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.noninteractive.rounding = Rounding::same(8.0);
    visuals.widgets.inactive.bg_fill = SURFACE;
    visuals.widgets.inactive.weak_bg_fill = SURFACE_ALT;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.inactive.rounding = Rounding::same(8.0);
    visuals.widgets.hovered.bg_fill = ACCENT_SOFT;
    visuals.widgets.hovered.weak_bg_fill = ACCENT_SOFT;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.hovered.rounding = Rounding::same(8.0);
    visuals.widgets.hovered.expansion = 0.0;
    visuals.widgets.active.bg_fill = ACCENT_SOFT;
    visuals.widgets.active.weak_bg_fill = ACCENT_SOFT;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT_DARK);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.active.rounding = Rounding::same(8.0);
    visuals.widgets.active.expansion = 0.0;
    visuals.widgets.open.bg_fill = SURFACE;
    visuals.widgets.open.weak_bg_fill = SURFACE;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.open.rounding = Rounding::same(8.0);
    style.visuals = visuals;
    ctx.set_style(style);
}

pub fn setup(ctx: &egui::Context) {
    install_fonts(ctx);
    apply_style(ctx);
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Soft,
    Danger,
    Ghost,
}

pub fn button(ui: &mut Ui, text: &str, kind: ButtonKind, size: Vec2, enabled: bool) -> Response {
    let (fill, stroke, text_color) = match kind {
        ButtonKind::Primary => (ACCENT, Stroke::new(1.0_f32, ACCENT), Color32::WHITE),
        ButtonKind::Secondary => (SURFACE, Stroke::new(1.0_f32, BORDER_STRONG), TEXT_SECONDARY),
        ButtonKind::Soft => (
            ACCENT_SOFT,
            Stroke::new(1.0_f32, Color32::from_rgb(188, 221, 255)),
            ACCENT_DARK,
        ),
        ButtonKind::Danger => (
            SURFACE,
            Stroke::new(1.0_f32, Color32::from_rgb(252, 185, 185)),
            DANGER,
        ),
        ButtonKind::Ghost => (Color32::TRANSPARENT, Stroke::NONE, TEXT_SECONDARY),
    };
    let widget = Button::new(
        RichText::new(text)
            .font(font(13.5, kind != ButtonKind::Ghost))
            .color(text_color),
    )
    .fill(fill)
    .stroke(stroke)
    .rounding(Rounding::same(8.0))
    .min_size(size);
    ui.add_enabled(enabled, widget)
}

pub fn field_label(ui: &mut Ui, text: &str) {
    ui.add_space(2.0);
    ui.label(rich(text, 12.5, MUTED));
    ui.add_space(-3.0);
}

pub fn singleline(ui: &mut Ui, value: &mut String, hint: &str, width: f32) -> Response {
    ui.add(
        egui::TextEdit::singleline(value)
            .hint_text(RichText::new(hint).color(FAINT))
            .font(font(14.0, false))
            .text_color(TEXT)
            .desired_width(width)
            .margin(egui::Margin::symmetric(10.0, 8.0)),
    )
}

pub fn multiline(ui: &mut Ui, value: &mut String, hint: &str, rows: usize) -> Response {
    ui.add(
        egui::TextEdit::multiline(value)
            .hint_text(RichText::new(hint).color(FAINT))
            .font(font(14.0, false))
            .text_color(TEXT)
            .desired_width(f32::INFINITY)
            .desired_rows(rows)
            .margin(egui::Margin::symmetric(10.0, 8.0)),
    )
}

pub fn separator(ui: &mut Ui, space_before: f32, space_after: f32) {
    ui.add_space(space_before);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, BORDER);
    ui.add_space(space_after);
}

/// A compact brand mark: rounded blue square with a white check mark.
pub fn draw_logo(ui: &mut Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(size, size), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, Rounding::same(size * 0.25), ACCENT);
    let stroke = Stroke::new((size * 0.095).max(2.0), Color32::WHITE);
    let points = [
        Pos2::new(rect.left() + size * 0.25, rect.top() + size * 0.53),
        Pos2::new(rect.left() + size * 0.43, rect.top() + size * 0.71),
        Pos2::new(rect.left() + size * 0.76, rect.top() + size * 0.32),
    ];
    painter.line_segment([points[0], points[1]], stroke);
    painter.line_segment([points[1], points[2]], stroke);
}
