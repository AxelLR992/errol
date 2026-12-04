//! Diagram property sheet: name, DBMS and display preferences.

use egui::{ComboBox, DragValue, Grid, TextEdit, Ui};
use errol_core::Diagram;

pub fn show(ui: &mut Ui, d: &mut Diagram) {
    Grid::new("diagram_props").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
        ui.label("Name:");
        ui.add(TextEdit::singleline(&mut d.name).desired_width(280.0));
        ui.end_row();
        ui.label("DBMS:");
        let current = errol_core::dialect::get(&d.dbms).name();
        ComboBox::from_id_salt("dbms").selected_text(current).show_ui(ui, |ui| {
            for dl in errol_core::dialect::registry() {
                ui.selectable_value(&mut d.dbms, dl.id().to_string(), dl.name());
            }
        });
        ui.end_row();
        ui.label("Comment:");
        ui.add(TextEdit::multiline(&mut d.comment).desired_width(280.0).desired_rows(3));
        ui.end_row();
    });
    ui.separator();
    ui.strong("Display preferences");
    display_options(ui, d);
}

pub fn display_options(ui: &mut Ui, d: &mut Diagram) {
    let o = &mut d.display;
    ui.checkbox(&mut o.show_data_types, "Show data types");
    ui.checkbox(&mut o.show_key_flags, "Show key indicators (<pk>, <fk>, <ak>)");
    ui.checkbox(&mut o.show_not_null, "Show null / not null");
    ui.checkbox(&mut o.show_schema, "Show schema in table names");
    ui.checkbox(&mut o.show_reference_names, "Show reference names");
    ui.checkbox(&mut o.show_cardinality, "Show cardinality");
    ui.checkbox(&mut o.orthogonal_references, "Orthogonal reference lines");
    ui.checkbox(&mut o.show_grid, "Show grid");
    ui.horizontal(|ui| {
        ui.checkbox(&mut o.snap_to_grid, "Snap to grid");
        ui.add(DragValue::new(&mut o.grid_size).range(2.0..=100.0).suffix(" px"));
    });
}
