//! Small conversions and widgets shared by the app.

use egui::{Color32, Ui};
use errol_core::Color;

pub fn c32(c: Color) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), c.a())
}

pub fn from_c32(c: Color32) -> Color {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    Color::rgba(r, g, b, a)
}

/// Color button editing a model color (with alpha).
pub fn color_edit(ui: &mut Ui, color: &mut Color) -> egui::Response {
    let mut c = c32(*color);
    let r = ui.color_edit_button_srgba(&mut c);
    if r.changed() {
        *color = from_c32(c);
    }
    r
}

/// Row of palette swatches; returns the clicked color.
pub fn palette(ui: &mut Ui, current: Option<Color>) -> Option<Color> {
    let mut picked = None;
    for &c in errol_core::model::TABLE_PALETTE {
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::click());
        let selected = current == Some(c);
        ui.painter().rect_filled(rect.shrink(1.0), 3.0, c32(c));
        if selected || resp.hovered() {
            ui.painter().rect_stroke(
                rect,
                3.0,
                egui::Stroke::new(2.0, ui.visuals().strong_text_color()),
                egui::StrokeKind::Inside,
            );
        }
        if resp.on_hover_text(c.to_hex()).clicked() {
            picked = Some(c);
        }
    }
    picked
}

/// Edits an optional number through a small text field ("" = none).
pub fn opt_u32(ui: &mut Ui, value: &mut Option<u32>, enabled: bool, width: f32) -> egui::Response {
    let mut s = value.map(|v| v.to_string()).unwrap_or_default();
    let h = ui.spacing().interact_size.y;
    let r = ui.add_enabled_ui(enabled, |ui| ui.add_sized([width, h], egui::TextEdit::singleline(&mut s))).inner;
    if r.changed() {
        let digits: String = s.chars().filter(char::is_ascii_digit).collect();
        *value = digits.parse().ok();
    }
    r
}

/// Edits an `Option<String>` through a text field ("" = none).
pub fn opt_text(ui: &mut Ui, value: &mut Option<String>, width: f32, hint: &str) -> egui::Response {
    let mut s = value.clone().unwrap_or_default();
    let r = sized_text(ui, &mut s, width, hint);
    if r.changed() {
        *value = if s.is_empty() { None } else { Some(s) };
    }
    r
}

/// Single-line text field with an exact width (also inside grids, where
/// `desired_width` is capped by the column width of the previous frame).
pub fn sized_text(ui: &mut Ui, s: &mut String, width: f32, hint: &str) -> egui::Response {
    let h = ui.spacing().interact_size.y;
    ui.add_sized([width, h], egui::TextEdit::singleline(s).hint_text(hint))
}
