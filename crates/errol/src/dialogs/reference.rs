//! Reference (foreign key) property sheet.

use egui::{ComboBox, Grid, TextEdit, Ui};
use errol_core::dialect::{Dialect, SqlOptions};
use errol_core::{ops, Diagram, Id, Join, RefAction};

use super::{sql_preview, tabs, RefTab};

pub fn show(ui: &mut Ui, d: &mut Diagram, id: Id, tab: &mut RefTab, dialect: &'static dyn Dialect) {
    tabs(
        ui,
        tab,
        &[(RefTab::General, "General"), (RefTab::Joins, "Joins"), (RefTab::Integrity, "Integrity"), (RefTab::Preview, "Preview")],
    );
    match tab {
        RefTab::General => general(ui, d, id),
        RefTab::Joins => joins(ui, d, id, dialect),
        RefTab::Integrity => integrity(ui, d, id),
        RefTab::Preview => {
            if let Some(r) = d.reference(id) {
                sql_preview(ui, &dialect.generate_reference(d, r, &SqlOptions::default()));
            }
        }
    }
}

fn table_combo(ui: &mut Ui, salt: &str, tables: &[(Id, String)], value: &mut Id) -> bool {
    let mut changed = false;
    let current = tables.iter().find(|t| t.0 == *value).map(|t| t.1.clone()).unwrap_or_default();
    ComboBox::from_id_salt(salt).selected_text(current).width(220.0).show_ui(ui, |ui| {
        for (tid, name) in tables {
            if ui.selectable_value(value, *tid, name).changed() {
                changed = true;
            }
        }
    });
    changed
}

fn general(ui: &mut Ui, d: &mut Diagram, id: Id) {
    let tables: Vec<(Id, String)> = d.tables.iter().map(|t| (t.id, t.qualified_name())).collect();
    let card = d.reference(id).map(|r| r.cardinality(d));
    let Some(r) = d.reference_mut(id) else { return };
    let (old_parent, old_child) = (r.parent, r.child);
    Grid::new("ref_general").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
        ui.label("Constraint name:");
        ui.add(TextEdit::singleline(&mut r.name).desired_width(300.0));
        ui.end_row();
        ui.label("Parent table:");
        table_combo(ui, "ref_parent", &tables, &mut r.parent);
        ui.end_row();
        ui.label("Child table:");
        table_combo(ui, "ref_child", &tables, &mut r.child);
        ui.end_row();
        ui.label("Comment:");
        ui.add(TextEdit::multiline(&mut r.comment).desired_width(300.0).desired_rows(3));
        ui.end_row();
        if let Some(c) = card {
            ui.label("Cardinality:");
            ui.label(format!(
                "{}, {}  (parent {} / child {})",
                if c.one_to_one { "one-to-one" } else { "one-to-many" },
                if c.mandatory { "mandatory" } else { "optional" },
                c.parent_label(),
                c.child_label()
            ))
            .on_hover_text(
                "Derived from the physical model: NOT NULL FK columns make the parent mandatory; \
                 FK columns that are the PK or a unique key make it one-to-one.",
            );
            ui.end_row();
        }
    });
    if r.parent != old_parent || r.child != old_child {
        // Joins refer to columns of the old tables: they no longer apply.
        r.joins.clear();
        r.waypoints.clear();
    }
}

fn joins(ui: &mut Ui, d: &mut Diagram, id: Id, dialect: &dyn Dialect) {
    let Some(r) = d.reference(id) else { return };
    let (Some(parent), Some(child)) = (d.table(r.parent), d.table(r.child)) else { return };
    let pcols: Vec<(Id, String)> = parent.columns.iter().map(|c| (c.id, format!("{} ({})", c.name, c.data_type))).collect();
    let ccols: Vec<(Id, String)> = child.columns.iter().map(|c| (c.id, format!("{} ({})", c.name, c.data_type))).collect();
    let (pname, cname) = (parent.name.clone(), child.name.clone());

    ui.horizontal(|ui| {
        if ui
            .button("Reuse / migrate parent key")
            .on_hover_text("Rebuild the joins from the parent's primary key, reusing or creating child columns")
            .clicked()
        {
            ops::rebuild_joins(d, id, dialect);
        }
    });
    ui.add_space(6.0);
    let Some(r) = d.reference_mut(id) else { return };
    let mut remove = None;
    Grid::new("joins").striped(true).num_columns(3).spacing([10.0, 4.0]).show(ui, |ui| {
        ui.strong(format!("Parent: {pname}"));
        ui.strong(format!("Child: {cname}"));
        ui.label("");
        ui.end_row();
        for (i, j) in r.joins.iter_mut().enumerate() {
            let pick = |ui: &mut Ui, salt: (&str, usize), cols: &[(Id, String)], v: &mut Id| {
                let cur = cols.iter().find(|c| c.0 == *v).map(|c| c.1.clone()).unwrap_or("?".into());
                ComboBox::from_id_salt(salt).selected_text(cur).width(200.0).show_ui(ui, |ui| {
                    for (cid, n) in cols {
                        ui.selectable_value(v, *cid, n);
                    }
                });
            };
            pick(ui, ("jp", i), &pcols, &mut j.parent_column);
            pick(ui, ("jc", i), &ccols, &mut j.child_column);
            if ui.small_button("🗑").clicked() {
                remove = Some(i);
            }
            ui.end_row();
        }
    });
    if let Some(i) = remove {
        r.joins.remove(i);
    }
    if let (Some(p), Some(c)) = (pcols.first(), ccols.first()) {
        if ui.button("➕ Add join").clicked() {
            r.joins.push(Join { parent_column: p.0, child_column: c.0 });
        }
    }
    if r.joins.is_empty() {
        ui.label("This reference has no joins: no FOREIGN KEY will be generated.");
    }
}

fn integrity(ui: &mut Ui, d: &mut Diagram, id: Id) {
    let Some(r) = d.reference_mut(id) else { return };
    let action = |ui: &mut Ui, salt: &str, v: &mut RefAction| {
        ComboBox::from_id_salt(salt).selected_text(v.label()).show_ui(ui, |ui| {
            for a in RefAction::ALL {
                ui.selectable_value(v, a, a.label());
            }
        });
    };
    Grid::new("integrity").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
        ui.label("On delete:");
        action(ui, "on_delete", &mut r.on_delete);
        ui.end_row();
        ui.label("On update:");
        action(ui, "on_update", &mut r.on_update);
        ui.end_row();
        ui.label("Deferrable:");
        ui.checkbox(&mut r.deferrable, "DEFERRABLE INITIALLY DEFERRED");
        ui.end_row();
    });
}
