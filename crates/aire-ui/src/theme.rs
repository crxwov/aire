use egui::{
    Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, Visuals,
};

/// Palette tokens matching the `deytt. × Nothing × Apple Pro Apps` reference.
pub mod colors {
    use egui::Color32;

    pub const BG: Color32 = Color32::from_rgb(0xF6, 0xF6, 0xF6);
    pub const SURFACE: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
    pub const SURFACE_SUBTLE: Color32 = Color32::from_rgb(0xFA, 0xFA, 0xFA);
    pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(0x14, 0x14, 0x14);
    pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(0x85, 0x85, 0x85);
    pub const BORDER: Color32 = Color32::from_rgb(0xE1, 0xE1, 0xE1);
    pub const GRID: Color32 = Color32::from_rgb(0xDE, 0xDE, 0xDE);
    pub const ACCENT: Color32 = Color32::from_rgb(0xFF, 0x3B, 0x30);
    pub const DISABLED: Color32 = Color32::from_rgb(0xC8, 0xC8, 0xC8);
    pub const TOOLTIP_BG: Color32 = Color32::from_rgb(0x1F, 0x1F, 0x1F);
    pub const SPECTRUM_LINE: Color32 = Color32::from_rgb(0x9A, 0x9A, 0x9A);
    pub const SPECTRUM_DOT: Color32 = Color32::from_rgb(0xB8, 0xB8, 0xB8);
    pub const METER_OFF: Color32 = Color32::from_rgb(0xEC, 0xEC, 0xEC);
    pub const METER_ON: Color32 = Color32::from_rgb(0x2B, 0x2B, 0x2B);
    pub const HOVER: Color32 = Color32::from_rgb(0xF0, 0xF0, 0xF0);
}

pub const RADIUS_CARD: u8 = 12;
pub const RADIUS_CONTROL: u8 = 8;
pub const FONT_MONO: &str = "mono";

pub fn mono_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FONT_MONO.into()))
}

pub fn sans_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

/// Install bundled OFL fonts (`Inter`, `JetBrains Mono`) and configure crisp light visuals.
pub fn configure_theme(ctx: &Context) {
    let mut fonts = FontDefinitions::default();

    let inter_bytes: &'static [u8] = include_bytes!("../../../assets/fonts/Inter-Regular.ttf");
    let mono_bytes: &'static [u8] = include_bytes!("../../../assets/fonts/JetBrainsMono.ttf");

    fonts.font_data.insert(
        "inter".to_owned(),
        FontData::from_static(inter_bytes).into(),
    );
    fonts.font_data.insert(
        "jetbrains_mono".to_owned(),
        FontData::from_static(mono_bytes).into(),
    );

    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "inter".to_owned());
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .insert(0, "jetbrains_mono".to_owned());
    fonts.families.insert(
        FontFamily::Name(FONT_MONO.into()),
        vec!["jetbrains_mono".to_owned(), "inter".to_owned()],
    );

    ctx.set_fonts(fonts);

    let mut visuals = Visuals::light();
    visuals.window_fill = colors::BG;
    visuals.panel_fill = colors::BG;
    visuals.extreme_bg_color = colors::SURFACE;
    visuals.faint_bg_color = colors::SURFACE_SUBTLE;
    visuals.override_text_color = Some(colors::TEXT_PRIMARY);
    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(0xFF, 0x3B, 0x30, 0x30);
    visuals.selection.stroke = Stroke::new(1.0, colors::ACCENT);

    visuals.widgets.noninteractive.bg_fill = colors::SURFACE;
    visuals.widgets.noninteractive.weak_bg_fill = colors::SURFACE;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, colors::BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, colors::TEXT_PRIMARY);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(RADIUS_CONTROL);

    visuals.widgets.inactive.bg_fill = colors::SURFACE;
    visuals.widgets.inactive.weak_bg_fill = colors::SURFACE;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, colors::BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, colors::TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(RADIUS_CONTROL);

    visuals.widgets.hovered.bg_fill = colors::HOVER;
    visuals.widgets.hovered.weak_bg_fill = colors::HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, colors::DISABLED);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, colors::TEXT_PRIMARY);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(RADIUS_CONTROL);

    visuals.widgets.active.bg_fill = colors::HOVER;
    visuals.widgets.active.weak_bg_fill = colors::HOVER;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, colors::TEXT_PRIMARY);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, colors::TEXT_PRIMARY);
    visuals.widgets.active.corner_radius = CornerRadius::same(RADIUS_CONTROL);

    visuals.window_corner_radius = CornerRadius::same(RADIUS_CONTROL);
    visuals.menu_corner_radius = CornerRadius::same(RADIUS_CONTROL);
    visuals.popup_shadow.color = Color32::from_rgba_unmultiplied(0, 0, 0, 18);
    visuals.popup_shadow.blur = 12;
    visuals.popup_shadow.spread = 0;

    ctx.set_theme(egui::Theme::Light);
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style_of(egui::Theme::Light)).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    ctx.set_style_of(egui::Theme::Light, style);
}
