//! Look: cards with rounded corners in one of the colour themes, light or dark. The Arctic
//! style changes the shapes too: rounder, white controls with a fine edge, a round main button.
use crate::palette::{self, Mode};
use eframe::egui::{self, Color32, CornerRadius, Stroke};

fn rgb(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

/// Between two colours: 0 = the first, 1 = the second.
fn mix(a: u32, b: u32, share: f32) -> Color32 {
    rgb(a).lerp_to_gamma(rgb(b), share)
}

/// Uses a theme from now on, for the title bar too.
pub fn choose(ctx: &egui::Context, mode: Mode, id: &str) {
    let dark = match mode {
        Mode::Light => false,
        Mode::Dark => true,
        Mode::System => ctx.system_theme() == Some(egui::Theme::Dark),
    };
    palette::choose(id, dark);
    let (wish, bar) = match mode {
        Mode::Light => (egui::ThemePreference::Light, egui::SystemTheme::Light),
        Mode::Dark => (egui::ThemePreference::Dark, egui::SystemTheme::Dark),
        Mode::System => (egui::ThemePreference::System, egui::SystemTheme::SystemDefault),
    };
    ctx.set_theme(wish);
    ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(bar));
    apply(ctx);
}

/// Every frame: with "like Windows" take over a change of Windows.
pub fn follow(ctx: &egui::Context, mode: Mode, id: &str) {
    if mode == Mode::System && (ctx.system_theme() == Some(egui::Theme::Dark)) != palette::is_dark() {
        choose(ctx, mode, id);
    }
}

#[rustfmt::skip]
mod colours {
    use super::*;
    pub fn bg() -> Color32 { rgb(palette::bg()) }
    pub fn panel() -> Color32 { rgb(palette::header()) }
    pub fn card() -> Color32 { rgb(palette::surface()) }
    pub fn border() -> Color32 { rgb(palette::line()) }
    pub fn text() -> Color32 { rgb(palette::text()) }
    pub fn muted() -> Color32 { rgb(palette::muted()) }
    pub fn accent() -> Color32 { rgb(palette::accent()) }
    /// Matches and folders.
    pub fn mark() -> Color32 { rgb(palette::amber()) }
    pub fn red() -> Color32 { rgb(palette::danger()) }
}
pub use colours::*;

/// Text on a chosen button or line: a bit stronger where the accent is weak.
pub fn chosen_text() -> Color32 {
    match (palette::is_arctic(), palette::is_dark()) {
        (true, true) => mix(palette::accent(), 0xFF_FFFF, 0.35),
        (true, false) => mix(palette::accent(), 0, 0.2),
        (false, true) if palette::is_editor() => mix(palette::accent(), 0xFF_FFFF, 0.35),
        (false, false) if palette::is_editor() => mix(palette::accent(), 0, 0.2),
        _ => accent(),
    }
}

/// Bars behind names in the side bar.
pub fn bar() -> Color32 {
    rgb(palette::bar())
}

/// Height of a row of the table.
pub fn row_height() -> f32 {
    if palette::is_arctic() { 28.0 } else { 22.0 }
}

/// Height of fields and buttons.
pub const H: f32 = 26.0;

fn apply(ctx: &egui::Context) {
    let arctic = palette::is_arctic();
    let mut v = if palette::is_dark() { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = bg();
    v.window_fill = panel();
    v.extreme_bg_color = rgb(palette::input());
    // Every second row; in a theme with white cards on white it takes the colour of the bars.
    v.faint_bg_color = if card() == bg() { panel() } else { card() };
    v.selection.bg_fill = accent().gamma_multiply(match (arctic, palette::is_dark()) {
        (true, true) | (false, false) => 0.18,
        (true, false) => 0.1,
        (false, dark) if palette::is_editor() => palette::EDITOR_MARK[usize::from(dark)],
        (false, true) => 0.32,
    });
    let chosen = chosen_text();
    v.selection.stroke = Stroke::new(1.0_f32, chosen);
    v.hyperlink_color = accent();
    let r = CornerRadius::same(if arctic { 5 } else { 4 });
    for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = r;
    }
    v.widgets.noninteractive.bg_fill = card();
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, border());
    v.widgets.inactive.bg_fill = mix(palette::surface2(), palette::muted(), 0.22);
    v.widgets.inactive.weak_bg_fill = mix(palette::surface2(), palette::line(), 0.4);
    v.widgets.hovered.bg_fill = mix(palette::surface2(), palette::muted(), 0.32);
    v.widgets.hovered.weak_bg_fill = mix(palette::surface2(), palette::line(), 0.9);
    v.widgets.active.bg_fill = accent().gamma_multiply(0.6);
    v.widgets.active.weak_bg_fill = v.widgets.hovered.weak_bg_fill;
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, accent());
    for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.fg_stroke.color = text();
    }
    if arctic {
        v.faint_bg_color = if palette::is_dark() { panel() } else { bg() };
        let (rest, over) = if palette::is_dark() { (palette::surface2(), palette::line()) } else { (palette::surface(), palette::bg()) };
        v.widgets.inactive.weak_bg_fill = rgb(rest);
        v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, border());
        v.widgets.hovered.weak_bg_fill = rgb(over);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, mix(palette::line(), palette::muted(), 0.5));
        v.widgets.active.weak_bg_fill = rgb(over);
        v.window_corner_radius = CornerRadius::same(12);
        v.menu_corner_radius = CornerRadius::same(10);
    }
    v.widgets.open.weak_bg_fill = v.widgets.hovered.weak_bg_fill;
    v.widgets.open.bg_fill = v.widgets.hovered.bg_fill;
    ctx.set_visuals_of(egui::Theme::Light, v.clone());
    ctx.set_visuals_of(egui::Theme::Dark, v);
    ctx.all_styles_mut(|s| {
    s.spacing.item_spacing = egui::vec2(8.0, 6.0);
    s.spacing.button_padding = egui::vec2(10.0, 3.0);
    s.spacing.slider_width = 160.0;
    s.spacing.interact_size.y = 22.0;
    s.spacing.icon_width = 15.0;
    for (style, size) in if arctic {
        [(egui::TextStyle::Body, 14.0), (egui::TextStyle::Button, 14.0), (egui::TextStyle::Small, 12.0), (egui::TextStyle::Heading, 21.0), (egui::TextStyle::Monospace, 13.5)]
    } else {
        [(egui::TextStyle::Body, 13.0), (egui::TextStyle::Button, 13.0), (egui::TextStyle::Small, 11.0), (egui::TextStyle::Heading, 18.0), (egui::TextStyle::Monospace, 13.0)]
    } {
        if let Some(f) = s.text_styles.get_mut(&style) {
            f.size = size;
        }
    }
    // A wide scroll bar that is always there and easy to grab.
    s.spacing.scroll = egui::style::ScrollStyle { bar_width: 14.0, handle_min_length: 44.0, bar_inner_margin: 4.0, bar_outer_margin: 2.0, foreground_color: false, ..egui::style::ScrollStyle::solid() };
    });
}

/// Primary button in the accent colour.
pub fn primary_button(ui: &mut egui::Ui, enabled: bool, text: &str) -> egui::Response {
    ui.add_enabled(
        enabled,
        egui::Button::new(egui::RichText::new(text).strong().color(rgb(palette::on_accent_fill())))
            .fill(rgb(palette::accent_fill()))
            .corner_radius(if palette::is_arctic() { H / 2.0 } else { 4.0 })
            .min_size(egui::vec2(104.0, H)),
    )
}

/// An entry of the menu "Design", drawn the same in all tools: a ring, with a dot when chosen.
pub fn design_mark(ui: &mut egui::Ui, on: bool, name: &str) -> egui::Response {
    ui.scope(|ui| {
        let ring = egui::Stroke::new(1.2_f32, ui.visuals().text_color().gamma_multiply(0.65));
        let dot = ui.visuals().hyperlink_color;
        let w = &mut ui.visuals_mut().widgets;
        for s in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active] {
            s.bg_fill = egui::Color32::TRANSPARENT;
            s.bg_stroke = ring;
        }
        let r = ui.radio(on, name);
        if on {
            let size = ui.spacing().icon_width;
            let middle = egui::pos2(r.rect.left() + size / 2.0, r.rect.center().y);
            ui.painter().circle_filled(middle, size / 4.0, dot);
        }
        r
    })
    .inner
}

/// The last entry of the menu "Design", plain like the others.
pub fn design_next(ui: &mut egui::Ui, name: &str) -> egui::Response {
    ui.scope(|ui| {
        let s = &mut ui.visuals_mut().widgets.inactive;
        s.weak_bg_fill = egui::Color32::TRANSPARENT;
        s.bg_stroke = egui::Stroke::NONE;
        let wide = egui::vec2(ui.available_width(), 0.0);
        ui.add(egui::Button::new(name).shortcut_text("F12").min_size(wide))
    })
    .inner
}
