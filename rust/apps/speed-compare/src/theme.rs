//! Visual language for the program-speed comparison tool.

use eframe::egui::{
    self, Align2, Button, Color32, FontData, FontDefinitions, FontFamily, FontId, Pos2, Response,
    RichText, Rounding, Sense, Stroke, TextStyle, Ui, Vec2,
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
pub const ACCENT: Color32 = Color32::from_rgb(37, 99, 235);
pub const ACCENT_DARK: Color32 = Color32::from_rgb(29, 78, 216);
pub const ACCENT_SOFT: Color32 = Color32::from_rgb(234, 242, 255);
pub const A_COLOR: Color32 = Color32::from_rgb(37, 99, 235);
pub const A_SOFT: Color32 = Color32::from_rgb(233, 242, 255);
pub const A_BORDER: Color32 = Color32::from_rgb(178, 210, 255);
pub const B_COLOR: Color32 = Color32::from_rgb(234, 88, 12);
pub const B_SOFT: Color32 = Color32::from_rgb(255, 243, 230);
pub const B_BORDER: Color32 = Color32::from_rgb(253, 200, 151);
pub const SUCCESS: Color32 = Color32::from_rgb(21, 128, 61);
pub const SUCCESS_BG: Color32 = Color32::from_rgb(236, 253, 243);
pub const SUCCESS_BORDER: Color32 = Color32::from_rgb(167, 227, 190);
pub const WARNING: Color32 = Color32::from_rgb(180, 83, 9);
pub const WARNING_BG: Color32 = Color32::from_rgb(255, 247, 230);
pub const DANGER: Color32 = Color32::from_rgb(220, 38, 38);
pub const DANGER_BG: Color32 = Color32::from_rgb(254, 242, 242);
pub const DANGER_BORDER: Color32 = Color32::from_rgb(252, 165, 165);
pub const GRID: Color32 = Color32::from_rgb(238, 242, 247);

pub fn slot_color(slot: speed_core::ProgramSlot) -> Color32 {
    match slot {
        speed_core::ProgramSlot::A => A_COLOR,
        speed_core::ProgramSlot::B => B_COLOR,
    }
}

pub fn slot_soft(slot: speed_core::ProgramSlot) -> Color32 {
    match slot {
        speed_core::ProgramSlot::A => A_SOFT,
        speed_core::ProgramSlot::B => B_SOFT,
    }
}

pub fn slot_border(slot: speed_core::ProgramSlot) -> Color32 {
    match slot {
        speed_core::ProgramSlot::A => A_BORDER,
        speed_core::ProgramSlot::B => B_BORDER,
    }
}

pub fn font(size: f32, bold: bool) -> FontId {
    if bold {
        FontId::new(size, bold_family())
    } else {
        FontId::new(size, FontFamily::Proportional)
    }
}

pub fn bold_family() -> FontFamily {
    FontFamily::Name("speed-bold".into())
}

pub fn rich(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text).font(font(size, false)).color(color)
}

pub fn rich_bold(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text).font(font(size, true)).color(color)
}

fn read_system_font(fonts_dir: &std::path::Path, names: &[&str]) -> Option<Vec<u8>> {
    for name in names {
        if let Ok(bytes) = std::fs::read(fonts_dir.join(name)) {
            if !bytes.is_empty() {
                return Some(bytes);
            }
        }
    }
    None
}

pub fn setup(ctx: &egui::Context) {
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".to_string());
    let fonts_dir = std::path::Path::new(&windir).join("Fonts");
    let regular = read_system_font(&fonts_dir, &["msyh.ttc", "msyh.ttf", "simsun.ttc"])
        .or_else(|| read_system_font(&fonts_dir, &["segoeui.ttf"]));
    let bold = read_system_font(&fonts_dir, &["msyhbd.ttc", "msyhbd.ttf", "simsunb.ttf"])
        .or_else(|| regular.clone());
    if let Some(regular) = regular {
        let bold = bold.unwrap_or_else(|| regular.clone());
        let mut definitions = FontDefinitions::default();
        definitions
            .font_data
            .insert("speed-regular".to_string(), FontData::from_owned(regular));
        definitions
            .font_data
            .insert("speed-bold".to_string(), FontData::from_owned(bold));
        definitions
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "speed-regular".to_string());
        definitions
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(1, "speed-bold".to_string());
        definitions.families.insert(
            bold_family(),
            vec!["speed-bold".to_string(), "speed-regular".to_string()],
        );
        definitions
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .push("speed-regular".to_string());
        ctx.set_fonts(definitions);
    }

    let mut style = (*ctx.style()).clone();
    style
        .text_styles
        .insert(TextStyle::Body, FontId::new(14.0, FontFamily::Proportional));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::new(13.5, bold_family()));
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
    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(37, 99, 235, 84);
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.noninteractive.bg_fill = SURFACE_ALT;
    visuals.widgets.noninteractive.weak_bg_fill = SURFACE_ALT;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.noninteractive.rounding = Rounding::same(8.0);
    visuals.widgets.inactive.bg_fill = SURFACE;
    visuals.widgets.inactive.weak_bg_fill = SURFACE_ALT;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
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

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Soft,
    DangerSolid,
    Ghost,
}

pub fn button(ui: &mut Ui, text: &str, kind: ButtonKind, size: Vec2, enabled: bool) -> Response {
    let (fill, stroke, text_color) = match kind {
        ButtonKind::Primary => (ACCENT, Stroke::new(1.0_f32, ACCENT), Color32::WHITE),
        ButtonKind::Secondary => (SURFACE, Stroke::new(1.0_f32, BORDER_STRONG), TEXT_SECONDARY),
        ButtonKind::Soft => (ACCENT_SOFT, Stroke::new(1.0_f32, A_BORDER), ACCENT_DARK),
        ButtonKind::DangerSolid => (DANGER, Stroke::new(1.0_f32, DANGER), Color32::WHITE),
        ButtonKind::Ghost => (Color32::TRANSPARENT, Stroke::NONE, TEXT_SECONDARY),
    };
    let widget = Button::new(RichText::new(text).font(font(13.5, true)).color(text_color))
        .fill(fill)
        .stroke(stroke)
        .rounding(Rounding::same(8.0))
        .min_size(size);
    ui.add_enabled(enabled, widget)
}

pub fn card_frame() -> egui::Frame {
    egui::Frame::none()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .rounding(Rounding::same(14.0))
        .inner_margin(egui::Margin::same(18.0))
}

pub fn field_label(ui: &mut Ui, text: &str) {
    ui.add_space(1.0);
    ui.label(rich(text, 12.5, MUTED));
    ui.add_space(-3.0);
}

pub fn singleline(ui: &mut Ui, value: &mut String, hint: &str, width: f32) -> Response {
    ui.add(
        egui::TextEdit::singleline(value)
            .hint_text(RichText::new(hint).color(FAINT))
            .font(font(13.0, false))
            .text_color(TEXT)
            .desired_width(width)
            .margin(egui::Margin::symmetric(10.0, 8.0)),
    )
}

pub fn separator(ui: &mut Ui, space_before: f32, space_after: f32) {
    ui.add_space(space_before);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, BORDER);
    ui.add_space(space_after);
}

/// Paint the speedometer brand mark used in the header.
pub fn draw_logo(ui: &mut Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(size, size), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        Rounding::same(size * 0.25),
        Color32::from_rgb(17, 31, 74),
    );
    let c = rect.center();
    let r = size * 0.27;
    painter.circle_stroke(
        c,
        r,
        Stroke::new(size * 0.055, Color32::from_rgb(166, 204, 255)),
    );
    painter.line_segment(
        [c, Pos2::new(c.x + size * 0.19, c.y - size * 0.17)],
        Stroke::new(size * 0.07, Color32::WHITE),
    );
    painter.circle_filled(c, size * 0.065, Color32::WHITE);
    painter.circle_filled(
        Pos2::new(c.x + size * 0.23, c.y - size * 0.21),
        size * 0.065,
        Color32::from_rgb(74, 222, 128),
    );
    painter.line_segment(
        [
            Pos2::new(rect.left() + size * 0.27, rect.bottom() - size * 0.24),
            Pos2::new(rect.left() + size * 0.47, rect.bottom() - size * 0.24),
        ],
        Stroke::new(size * 0.055, Color32::from_rgb(56, 189, 248)),
    );
    painter.line_segment(
        [
            Pos2::new(rect.left() + size * 0.27, rect.bottom() - size * 0.16),
            Pos2::new(rect.left() + size * 0.70, rect.bottom() - size * 0.16),
        ],
        Stroke::new(size * 0.055, Color32::from_rgb(251, 146, 60)),
    );
}

pub fn slot_badge(ui: &mut Ui, slot: speed_core::ProgramSlot, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(size * 1.7, size), Sense::hover());
    let (fill, fg, stroke) = match slot {
        speed_core::ProgramSlot::A => (A_SOFT, A_COLOR, A_BORDER),
        speed_core::ProgramSlot::B => (B_SOFT, B_COLOR, B_BORDER),
    };
    ui.painter().rect(
        rect,
        Rounding::same(size * 0.32),
        fill,
        Stroke::new(1.0_f32, stroke),
    );
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        slot.label(),
        font(size * 0.56, true),
        fg,
    );
}
