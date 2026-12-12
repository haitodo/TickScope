use egui::{Color32, Context, CornerRadius, FontId, Margin, Stroke, TextStyle, Vec2, Visuals};

pub const CANVAS: Color32 = Color32::from_rgb(17, 19, 24);
pub const BACKGROUND: Color32 = Color32::from_rgb(12, 14, 19);
pub const LOW: Color32 = Color32::from_rgb(26, 27, 33);
pub const SURFACE: Color32 = Color32::from_rgb(30, 32, 37);
pub const HIGH: Color32 = Color32::from_rgb(40, 42, 47);
pub const HOVER: Color32 = Color32::from_rgb(51, 53, 58);
pub const OUTLINE: Color32 = Color32::from_rgb(140, 144, 159);
pub const BORDER: Color32 = Color32::from_rgba_premultiplied(26, 28, 34, 102);
pub const DIVIDER: Color32 = Color32::from_rgba_premultiplied(16, 18, 21, 64);
pub const TEXT: Color32 = Color32::from_rgb(226, 226, 233);
pub const MUTED: Color32 = Color32::from_rgb(194, 198, 214);
pub const ACCENT: Color32 = TEXT;
pub const LIVE: Color32 = Color32::from_rgb(34, 197, 94);
pub const WARNING: Color32 = Color32::from_rgb(255, 182, 144);
pub const ERROR: Color32 = Color32::from_rgb(255, 180, 171);

// ---------------------------------------------------------------------------
// Secondary palette.
//
// These tones are deliberately separate constants even where two of them look
// almost identical: they drifted apart over time and are *not* interchangeable.
// Merging any pair is a visual change and needs a design review, not a
// refactor. Chart-internal series colours live in `chart::theme`.
// ---------------------------------------------------------------------------

/// Text tones, roughly brightest to faintest.
pub const TEXT_OVERLAY: Color32 = Color32::from_gray(190); // chart overlay info labels
pub const TEXT_AXIS: Color32 = MUTED; // chart axis price labels
pub const TEXT_SUBDUED: Color32 = Color32::from_gray(180); // legends, badges, secondary values
pub const TEXT_LABEL: Color32 = Color32::from_gray(160); // form labels and hints
pub const TEXT_FAINT: Color32 = Color32::from_gray(140); // helper text, inactive toggles
pub const TEXT_DISABLED: Color32 = Color32::from_gray(120); // zero / inactive counters

/// Row background tints for list panels.
///
/// Functions rather than constants: `Color32::from_rgba_unmultiplied` is not a
/// `const fn` in egui 0.29.
pub fn row_hover() -> Color32 {
    Color32::from_rgba_unmultiplied(255, 255, 255, 6)
}
pub fn row_stripe() -> Color32 {
    Color32::from_rgba_unmultiplied(255, 255, 255, 2)
}

/// Section headings, buttons and interactive highlights.
pub const INFO: Color32 = Color32::from_rgb(100, 220, 255); // start/stop counters

/// Coarse status colours, one per indicator; keep them separate.
pub const STATUS_ALERT: Color32 = Color32::from_rgb(255, 120, 120); // header: none live / stop
pub const STATUS_ALERT_SOFT: Color32 = Color32::from_rgb(255, 140, 140); // running counter

/// Configure once per dashboard so every native control shares the chart palette.
pub fn configure(ctx: &Context) {
    let mut style = (*ctx.global_style()).clone();
    style
        .text_styles
        .insert(TextStyle::Body, FontId::proportional(13.0));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::proportional(12.0));
    style
        .text_styles
        .insert(TextStyle::Small, FontId::proportional(11.0));
    style
        .text_styles
        .insert(TextStyle::Heading, FontId::proportional(17.0));
    style
        .text_styles
        .insert(TextStyle::Monospace, FontId::monospace(13.0));
    style.spacing.item_spacing = Vec2::new(8.0, 7.0);
    style.spacing.button_padding = Vec2::new(9.0, 5.0);
    style.spacing.interact_size.y = 26.0;
    style.spacing.window_margin = Margin::same(14);
    style.animation_time = 0.12;

    let mut visuals = Visuals::dark();
    visuals.panel_fill = CANVAS;
    visuals.window_fill = SURFACE;
    visuals.extreme_bg_color = BACKGROUND;
    visuals.faint_bg_color = LOW;
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.menu_corner_radius = CornerRadius::same(7);
    visuals.selection.bg_fill = HOVER;
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.open.bg_fill = SURFACE;
    visuals.widgets.open.weak_bg_fill = visuals.selection.bg_fill;
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, ACCENT);
    visuals.weak_text_color = Some(MUTED);
    visuals.hyperlink_color = ACCENT;
    visuals.warn_fg_color = WARNING;
    visuals.error_fg_color = ERROR;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.inactive.weak_bg_fill = HIGH;
    visuals.widgets.inactive.bg_fill = HIGH;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.hovered.weak_bg_fill = HOVER;
    visuals.widgets.hovered.bg_fill = HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, OUTLINE);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.active.weak_bg_fill = visuals.selection.bg_fill;
    visuals.widgets.active.bg_fill = visuals.selection.bg_fill;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT);
    for widget in [
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.corner_radius = CornerRadius::same(6);
        widget.expansion = 0.0;
    }
    style.visuals = visuals;
    ctx.set_global_style(style);
}
