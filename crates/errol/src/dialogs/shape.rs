//! Shape property sheet (decoration only, never part of the SQL).

use egui::{ComboBox, DragValue, Grid, TextEdit, Ui};
use errol_core::{Diagram, Id, ShapeKind};

use crate::util::color_edit;

pub fn show(ui: &mut Ui, d: &mut Diagram, id: Id) {
    let Some(s) = d.shape_mut(id) else { return };
    Grid::new("shape_props").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
        ui.label("Kind:");
        ComboBox::from_id_salt("shape_kind").selected_text(s.kind.label()).show_ui(ui, |ui| {
            for k in [ShapeKind::Rectangle, ShapeKind::RoundedRectangle, ShapeKind::Ellipse, ShapeKind::Note, ShapeKind::Text] {
                ui.selectable_value(&mut s.kind, k, k.label());
            }
        });
        ui.end_row();
        ui.label("Text:");
        ui.add(TextEdit::multiline(&mut s.text).desired_width(280.0).desired_rows(4));
        ui.end_row();
        ui.label("Font size:");
        ui.add(DragValue::new(&mut s.font_size).range(6.0..=72.0).speed(0.2));
        ui.end_row();
        ui.label("Text color:");
        color_edit(ui, &mut s.text_color);
        ui.end_row();
        ui.label("Fill:");
        color_edit(ui, &mut s.fill);
        ui.end_row();
        ui.label("Border:");
        ui.horizontal(|ui| {
            color_edit(ui, &mut s.stroke);
            ui.add(DragValue::new(&mut s.stroke_width).range(0.0..=10.0).speed(0.1).suffix(" px"));
        });
        ui.end_row();
        ui.label("Position:");
        ui.horizontal(|ui| {
            ui.add(DragValue::new(&mut s.rect.x).prefix("x "));
            ui.add(DragValue::new(&mut s.rect.y).prefix("y "));
        });
        ui.end_row();
        ui.label("Size:");
        ui.horizontal(|ui| {
            ui.add(DragValue::new(&mut s.rect.w).range(10.0..=5000.0).prefix("w "));
            ui.add(DragValue::new(&mut s.rect.h).range(10.0..=5000.0).prefix("h "));
        });
        ui.end_row();
    });
}
