//! Look: dark, cards with rounded corners, turquoise accent (like CompareCraft and LabPower).
use eframe::egui::{self, Color32, CornerRadius, Stroke};

pub const BG: Color32 = Color32::from_rgb(22, 24, 29);
pub const PANEL: Color32 = Color32::from_rgb(28, 30, 36);
pub const CARD: Color32 = Color32::from_rgb(33, 36, 43);
pub const BORDER: Color32 = Color32::from_rgb(50, 54, 63);
pub const ACCENT: Color32 = Color32::from_rgb(32, 201, 172);
pub const MUTED: Color32 = Color32::from_rgb(140, 146, 158);

/// Height of fields and buttons.
pub const H: f32 = 26.0;

pub fn apply(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = PANEL;
    v.extreme_bg_color = Color32::from_rgb(16, 18, 22);
    v.faint_bg_color = CARD;
    v.selection.bg_fill = ACCENT.gamma_multiply(0.32);
    v.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    v.hyperlink_color = ACCENT;
    let r = CornerRadius::same(4);
    for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = r;
    }
    v.widgets.noninteractive.bg_fill = CARD;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    v.widgets.inactive.bg_fill = Color32::from_rgb(62, 67, 80);
    v.widgets.inactive.weak_bg_fill = Color32::from_rgb(42, 45, 53);
    v.widgets.hovered.bg_fill = Color32::from_rgb(72, 78, 93);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(52, 56, 66);
    v.widgets.active.bg_fill = ACCENT.gamma_multiply(0.6);
    ctx.set_visuals(v);
    let mut s = (*ctx.style()).clone();
    s.spacing.item_spacing = egui::vec2(8.0, 6.0);
    s.spacing.button_padding = egui::vec2(10.0, 3.0);
    s.spacing.slider_width = 160.0;
    s.spacing.interact_size.y = 22.0;
    s.spacing.icon_width = 15.0;
    for (style, size) in [(egui::TextStyle::Body, 13.0), (egui::TextStyle::Button, 13.0), (egui::TextStyle::Small, 11.0), (egui::TextStyle::Heading, 18.0), (egui::TextStyle::Monospace, 13.0)] {
        if let Some(f) = s.text_styles.get_mut(&style) {
            f.size = size;
        }
    }
    // A wide scroll bar that is always there and easy to grab.
    s.spacing.scroll = egui::style::ScrollStyle { bar_width: 14.0, handle_min_length: 44.0, bar_inner_margin: 4.0, bar_outer_margin: 2.0, foreground_color: false, ..egui::style::ScrollStyle::solid() };
    ctx.set_style(s);
}

/// Primary button in the accent colour.
pub fn primary_button(ui: &mut egui::Ui, enabled: bool, text: &str) -> egui::Response {
    ui.add_enabled(
        enabled,
        egui::Button::new(egui::RichText::new(text).strong().color(Color32::from_rgb(8, 30, 26))).fill(ACCENT).min_size(egui::vec2(104.0, H)),
    )
}
