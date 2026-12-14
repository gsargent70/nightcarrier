//! NightCarrier's look: egui's Dark and Light themes tinted with the
//! logo's colours (night blue, mint and magenta), and the text size of
//! menus and windows. The terminal itself is drawn in each machine's own
//! colours and isn't affected.

use eframe::egui::{self, Color32, Stroke, Style, TextStyle};

/// The logo's mint (the cover's tagline colour).
const MINT: Color32 = Color32::from_rgb(0xAA, 0xF8, 0xD1);
/// A deep teal for the Light theme, where mint is too pale.
const TEAL: Color32 = Color32::from_rgb(0x1F, 0x7A, 0x5A);
/// The logo's night sky.
const NIGHT: Color32 = Color32::from_rgb(0x03, 0x02, 0x0D);
/// The logo's magenta, darkened so white text on it reads (4.7:1).
const MAGENTA: Color32 = Color32::from_rgb(0xA8, 0x4C, 0xC2);
/// A pale magenta for selections in the Light theme.
const LILAC: Color32 = Color32::from_rgb(0xEB, 0xC8, 0xF7);

/// Text sizes offered in Settings, in percent.
pub const TEXT_SIZES: [(u16, &str); 3] = [(100, "Normal"), (115, "Large"), (130, "Larger")];

/// Give a control the name a screen reader says (TERM-26): for one whose
/// label sits beside it in a grid rather than being part of it.
pub fn named(response: egui::Response, name: &str) -> egui::Response {
    response
        .ctx
        .accesskit_node_builder(response.id, |node| node.set_label(name.to_string()));
    response
}

/// Tint both of egui's themes and set the text size (`percent` of
/// egui's own sizes).
pub fn apply(ctx: &egui::Context, text_percent: u16) {
    let factor = f32::from(text_percent.clamp(80, 200)) / 100.0;
    let base = Style::default().text_styles;
    ctx.all_styles_mut(|style| {
        for (text_style, font) in &mut style.text_styles {
            if let Some(b) = base.get(text_style) {
                font.size = b.size * factor;
            }
        }
        // Keep a little room for the bigger text in buttons.
        style.spacing.button_padding.y = 1.0 * factor;
        tint(style);
    });
}

fn tint(style: &mut Style) {
    let v = &mut style.visuals;
    if v.dark_mode {
        v.panel_fill = Color32::from_rgb(0x16, 0x12, 0x1F);
        v.window_fill = Color32::from_rgb(0x1B, 0x16, 0x26);
        v.faint_bg_color = Color32::from_rgb(0x20, 0x1A, 0x2C);
        v.extreme_bg_color = Color32::from_rgb(0x0B, 0x09, 0x12);
        v.code_bg_color = Color32::from_rgb(0x24, 0x1E, 0x31);
        v.widgets.noninteractive.bg_fill = v.window_fill;
        v.widgets.noninteractive.weak_bg_fill = v.window_fill;
        v.widgets.inactive.weak_bg_fill = Color32::from_rgb(0x34, 0x2D, 0x42);
        v.widgets.inactive.bg_fill = Color32::from_rgb(0x34, 0x2D, 0x42);
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x46, 0x3C, 0x57);
        v.widgets.hovered.bg_fill = Color32::from_rgb(0x46, 0x3C, 0x57);
        v.widgets.active.weak_bg_fill = Color32::from_rgb(0x55, 0x48, 0x6A);
        v.widgets.active.bg_fill = Color32::from_rgb(0x55, 0x48, 0x6A);
        v.widgets.open.weak_bg_fill = Color32::from_rgb(0x46, 0x3C, 0x57);
        v.selection.bg_fill = MAGENTA;
        v.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
        v.hyperlink_color = MINT;
    } else {
        v.selection.bg_fill = LILAC;
        v.selection.stroke = Stroke::new(1.0_f32, Color32::from_rgb(0x2A, 0x0F, 0x35));
        v.hyperlink_color = TEAL;
    }
    // egui's own warning and error reds are hard to read on light panels
    // (and its error red on dark ones).
    v.error_fg_color = bad(v);
    v.warn_fg_color = if v.dark_mode {
        Color32::from_rgb(0xFF, 0x8F, 0x00)
    } else {
        Color32::from_rgb(0xA8, 0x4A, 0x00)
    };
}

/// The colours of the one main action on a screen: (fill, text).
fn primary_colours(ui: &egui::Ui) -> (Color32, Color32) {
    if ui.visuals().dark_mode {
        (MINT, NIGHT)
    } else {
        (TEAL, Color32::WHITE)
    }
}

/// A button for the main action on a screen (Connect, Try again), filled
/// in the logo's mint. Greys out like any other button when disabled.
pub fn primary(ui: &mut egui::Ui, enabled: bool, text: &str) -> egui::Response {
    let (fill, ink) = primary_colours(ui);
    let button = if enabled {
        egui::Button::new(egui::RichText::new(text).color(ink).strong()).fill(fill)
    } else {
        egui::Button::new(text)
    };
    ui.add_enabled(enabled, button)
}

/// "Good" text (a board that answers), readable on either theme's panels.
pub fn good(visuals: &egui::Visuals) -> Color32 {
    if visuals.dark_mode {
        Color32::from_rgb(0x50, 0xC8, 0x78)
    } else {
        Color32::from_rgb(0x1A, 0x7F, 0x45)
    }
}

/// Warning and error text, readable on either theme's panels.
pub fn bad(visuals: &egui::Visuals) -> Color32 {
    if visuals.dark_mode {
        Color32::from_rgb(0xE0, 0x60, 0x60)
    } else {
        Color32::from_rgb(0xB0, 0x2A, 0x2A)
    }
}

/// The heading style used in windows.
pub fn heading(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text).text_style(TextStyle::Heading)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG contrast ratio between two colours.
    fn contrast(a: Color32, b: Color32) -> f32 {
        let lum = |c: Color32| {
            let ch = |v: u8| {
                let v = f32::from(v) / 255.0;
                if v <= 0.03928 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * ch(c.r()) + 0.7152 * ch(c.g()) + 0.0722 * ch(c.b())
        };
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn brand_colours_are_readable() {
        assert!(contrast(MINT, NIGHT) >= 4.5);
        assert!(contrast(TEAL, Color32::WHITE) >= 4.5);
        assert!(contrast(MAGENTA, Color32::WHITE) >= 4.5);
        assert!(contrast(LILAC, Color32::from_rgb(0x2A, 0x0F, 0x35)) >= 4.5);
    }

    /// Status, warning and error text is readable on each theme's window
    /// and panel colours (it once was 2:1 on the light theme).
    #[test]
    fn status_colours_are_readable_in_both_themes() {
        for visuals in [egui::Visuals::dark(), egui::Visuals::light()] {
            let mut style = Style {
                visuals,
                ..Style::default()
            };
            tint(&mut style);
            let v = &style.visuals;
            for bg in [v.window_fill, v.panel_fill] {
                for c in [good(v), bad(v), v.warn_fg_color, v.error_fg_color] {
                    let r = contrast(c, bg);
                    assert!(r >= 4.5, "{c:?} on {bg:?}: {r:.2}");
                }
            }
        }
    }

    #[test]
    fn text_size_scales_every_style_and_resets() {
        let ctx = egui::Context::default();
        let body = |ctx: &egui::Context| ctx.style().text_styles[&TextStyle::Body].size;
        let normal = body(&ctx);
        apply(&ctx, 130);
        assert!((body(&ctx) - normal * 1.3).abs() < 0.01);
        // Applying again doesn't compound, and 100 % is egui's own size.
        apply(&ctx, 130);
        assert!((body(&ctx) - normal * 1.3).abs() < 0.01);
        apply(&ctx, 100);
        assert!((body(&ctx) - normal).abs() < 0.01);
    }
}
