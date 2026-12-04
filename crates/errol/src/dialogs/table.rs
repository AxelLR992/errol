//! Table property sheet: General / Columns / Keys / Indexes / Preview.

use egui::{Grid, ScrollArea, TextEdit, Ui};
use errol_core::dialect::{Dialect, SqlOptions};
use errol_core::{ops, CheckConstraint, Column, Diagram, Id, Identity, Index, IndexColumn, Key};

use super::{sql_preview, tabs, type_param_flags, type_picker, TableTab};
use crate::util::{color_edit, opt_text, opt_u32, palette, sized_text};

enum ColAction {
    Up(usize),
    Down(usize),
    Delete(Id),
    Insert(usize),
    /// Drag and drop: move the column at `from` so that it ends up at index `to`.
    Move { from: usize, to: usize },
}

pub fn show(ui: &mut Ui, d: &mut Diagram, id: Id, tab: &mut TableTab, dialect: &'static dyn Dialect) {
    tabs(
        ui,
        tab,
        &[
            (TableTab::General, "General"),
            (TableTab::Columns, "Columns"),
            (TableTab::Keys, "Keys & checks"),
            (TableTab::Indexes, "Indexes"),
            (TableTab::Preview, "Preview"),
        ],
    );
    match tab {
        TableTab::General => general(ui, d, id, dialect),
        TableTab::Columns => columns(ui, d, id, dialect),
        TableTab::Keys => keys(ui, d, id),
        TableTab::Indexes => indexes(ui, d, id, dialect),
        TableTab::Preview => {
            if let Some(t) = d.table(id) {
                let sql = dialect.generate_table(d, t, &SqlOptions::default());
                let refs: String = d
                    .references
                    .iter()
                    .filter(|r| r.child == id)
                    .map(|r| dialect.generate_reference(d, r, &SqlOptions::default()))
                    .collect::<Vec<_>>()
                    .join("\n");
                let all = if refs.is_empty() { sql } else { format!("{sql}\n{refs}") };
                sql_preview(ui, &all);
            }
        }
    }
}

fn general(ui: &mut Ui, d: &mut Diagram, id: Id, dialect: &dyn Dialect) {
    let Some(t) = d.table_mut(id) else { return };
    Grid::new("table_general").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
        ui.label("Name:");
        ui.add(TextEdit::singleline(&mut t.name).desired_width(300.0));
        ui.end_row();
        ui.label("Schema:");
        ui.add(TextEdit::singleline(&mut t.schema).desired_width(300.0).hint_text(dialect.default_schema()));
        ui.end_row();
        ui.label("Comment:");
        ui.add(TextEdit::multiline(&mut t.comment).desired_width(300.0).desired_rows(4));
        ui.end_row();
        ui.label("Color:");
        ui.horizontal(|ui| {
            if let Some(c) = palette(ui, Some(t.color)) {
                t.color = c;
            }
            ui.add_space(6.0);
            color_edit(ui, &mut t.color).on_hover_text("Custom color");
        });
        ui.end_row();
        ui.label("Statistics:");
        ui.label(format!(
            "{} columns, {} unique keys, {} indexes",
            t.columns.len(),
            t.unique_keys.len(),
            t.indexes.len()
        ));
        ui.end_row();
    });
}

fn columns(ui: &mut Ui, d: &mut Diagram, id: Id, dialect: &dyn Dialect) {
    let fk_cols = ops::fk_columns(d).remove(&id).unwrap_or_default();
    let Some(t) = d.table_mut(id) else { return };
    let mut actions: Vec<ColAction> = Vec::new();
    let mut pk_changes: Vec<(Id, bool)> = Vec::new();

    ui.horizontal(|ui| {
        if ui.button("➕ Add column").clicked() {
            actions.push(ColAction::Insert(t.columns.len()));
        }
        ui.label(
            egui::RichText::new("Drag ☰ to reorder · P = primary key, M = mandatory (NOT NULL), [] = array, ⇢ = foreign key column")
                .weak(),
        );
    });
    ui.add_space(4.0);

    ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
        // Drag and drop state: vertical center of each row, row being dragged.
        let mut row_mid: Vec<f32> = Vec::new();
        let mut dragging: Option<usize> = None;
        let mut dropped: Option<usize> = None;
        let grid = Grid::new("columns_grid").striped(true).num_columns(12).spacing([6.0, 4.0]).show(ui, |ui| {
            for h in ["", "", "Name", "Data type", "Length", "Scale", "[]", "P", "M", "Identity", "Default", "Comment"] {
                ui.strong(h);
            }
            ui.strong("");
            ui.end_row();
            let n = t.columns.len();
            let pk: Vec<Id> = t.pk_columns();
            for (i, c) in t.columns.iter_mut().enumerate() {
                let handle = ui
                    .add(egui::Label::new("☰").sense(egui::Sense::drag()).selectable(false))
                    .on_hover_cursor(egui::CursorIcon::Grab)
                    .on_hover_text("Drag to reorder");
                row_mid.push(handle.rect.center().y);
                if handle.dragged() {
                    dragging = Some(i);
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                }
                if handle.drag_stopped() {
                    dropped = Some(i);
                }
                ui.label(if fk_cols.contains(&c.id) { "⇢" } else { "" }).on_hover_text("Foreign key column");
                sized_text(ui, &mut c.name, 140.0, "name");
                type_picker(ui, &mut c.data_type, dialect, 110.0);
                let (len_ok, scale_ok) = type_param_flags(&c.data_type, dialect);
                opt_u32(ui, &mut c.data_type.length, len_ok, 44.0);
                opt_u32(ui, &mut c.data_type.scale, scale_ok, 36.0);
                ui.checkbox(&mut c.data_type.array, "");
                let mut in_pk = pk.contains(&c.id);
                if ui.checkbox(&mut in_pk, "").changed() {
                    pk_changes.push((c.id, in_pk));
                }
                let is_pk = pk.contains(&c.id);
                ui.add_enabled_ui(!is_pk, |ui| ui.checkbox(&mut c.mandatory, ""))
                    .response
                    .on_disabled_hover_text("Primary key columns are always mandatory");
                egui::ComboBox::from_id_salt(("identity", c.id))
                    .width(90.0)
                    .selected_text(match c.identity {
                        None => "",
                        Some(Identity::Always) => "Always",
                        Some(Identity::ByDefault) => "By default",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut c.identity, None, "(none)");
                        ui.selectable_value(&mut c.identity, Some(Identity::Always), "Always");
                        ui.selectable_value(&mut c.identity, Some(Identity::ByDefault), "By default");
                    });
                if c.identity.is_some() {
                    c.mandatory = true;
                }
                opt_text(ui, &mut c.default, 90.0, "");
                sized_text(ui, &mut c.comment, 160.0, "");
                ui.horizontal(|ui| {
                    if ui.add_enabled(i > 0, egui::Button::new("⏶").small()).on_hover_text("Move up").clicked() {
                        actions.push(ColAction::Up(i));
                    }
                    if ui.add_enabled(i + 1 < n, egui::Button::new("⏷").small()).on_hover_text("Move down").clicked() {
                        actions.push(ColAction::Down(i));
                    }
                    if ui.small_button("➕").on_hover_text("Insert a column below").clicked() {
                        actions.push(ColAction::Insert(i + 1));
                    }
                    if ui.small_button("🗑").on_hover_text("Delete column").clicked() {
                        actions.push(ColAction::Delete(c.id));
                    }
                });
                ui.end_row();
            }
        });
        // Where the dragged row would land: index in the list without it.
        let pointer_y = ui.ctx().pointer_interact_pos().map(|p| p.y);
        let target = |from: usize, y: f32| row_mid.iter().enumerate().filter(|(j, m)| *j != from && **m < y).count();
        if let (Some(from), Some(y)) = (dragging, pointer_y) {
            let rest: Vec<f32> = row_mid.iter().enumerate().filter(|(j, _)| *j != from).map(|(_, m)| *m).collect();
            if !rest.is_empty() {
                let to = target(from, y);
                let half = 12.0;
                let line_y = if to == 0 {
                    rest[0] - half
                } else if to == rest.len() {
                    rest[rest.len() - 1] + half
                } else {
                    (rest[to - 1] + rest[to]) / 2.0
                };
                let r = grid.response.rect;
                ui.painter().line_segment(
                    [egui::pos2(r.left(), line_y), egui::pos2(r.right(), line_y)],
                    egui::Stroke::new(2.0, ui.visuals().selection.stroke.color),
                );
            }
        }
        if let (Some(from), Some(y)) = (dropped, pointer_y) {
            let to = target(from, y);
            if to != from {
                actions.push(ColAction::Move { from, to });
            }
        }
        if t.columns.is_empty() {
            ui.add_space(8.0);
            ui.label("This table has no columns yet. Click “Add column”.");
        }
    });

    for (c, v) in pk_changes {
        t.set_pk_column(c, v);
    }
    for a in actions {
        match a {
            ColAction::Up(i) => d.table_mut(id).unwrap().columns.swap(i, i - 1),
            ColAction::Down(i) => d.table_mut(id).unwrap().columns.swap(i, i + 1),
            ColAction::Move { from, to } => {
                let cols = &mut d.table_mut(id).unwrap().columns;
                let c = cols.remove(from);
                cols.insert(to.min(cols.len()), c);
            }
            ColAction::Delete(c) => {
                ops::remove_column(d, id, c);
            }
            ColAction::Insert(i) => {
                let t = d.table_mut(id).unwrap();
                let first = t.columns.is_empty();
                let name = ops::unique_name(if first { "id" } else { "column" }, |n| {
                    t.columns.iter().any(|c| c.name.eq_ignore_ascii_case(n))
                });
                let dt = if first { dialect.default_pk_type() } else { dialect.default_column_type() };
                let mut c = Column::new(name, dt);
                let cid = c.id;
                if first {
                    c.mandatory = true;
                    c.identity = Some(Identity::Always);
                }
                t.columns.insert(i.min(t.columns.len()), c);
                if first {
                    t.set_pk_column(cid, true);
                }
            }
        }
    }
}

/// Checkboxes selecting an ordered list of columns.
fn column_set(ui: &mut Ui, t_columns: &[(Id, String)], selected: &mut Vec<Id>) {
    ui.horizontal_wrapped(|ui| {
        for (cid, name) in t_columns {
            let mut on = selected.contains(cid);
            if ui.checkbox(&mut on, name).changed() {
                if on {
                    selected.push(*cid);
                } else {
                    selected.retain(|c| c != cid);
                }
            }
        }
    });
}

fn keys(ui: &mut Ui, d: &mut Diagram, id: Id) {
    let Some(t) = d.table_mut(id) else { return };
    let cols: Vec<(Id, String)> = t.columns.iter().map(|c| (c.id, c.name.clone())).collect();
    let tname = t.name.clone();
    ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.heading("Primary key");
        match &mut t.primary_key {
            Some(pk) => {
                ui.horizontal(|ui| {
                    ui.label("Constraint name:");
                    ui.text_edit_singleline(&mut pk.name);
                });
                ui.horizontal(|ui| {
                    ui.label("Columns (in order):");
                    let n = pk.columns.len();
                    let mut swap = None;
                    for (i, c) in pk.columns.iter().enumerate() {
                        let name = cols.iter().find(|(id, _)| id == c).map(|x| x.1.as_str()).unwrap_or("?");
                        ui.label(egui::RichText::new(name).strong());
                        if i + 1 < n && ui.small_button("⇄").on_hover_text("Swap with next").clicked() {
                            swap = Some(i);
                        }
                    }
                    if let Some(i) = swap {
                        pk.columns.swap(i, i + 1);
                    }
                });
                ui.label(egui::RichText::new("Add or remove primary key columns with the P checkbox in the Columns tab.").weak());
            }
            None => {
                ui.label("No primary key. Tick the P checkbox of a column in the Columns tab to create one.");
            }
        }

        ui.add_space(10.0);
        ui.separator();
        ui.horizontal(|ui| {
            ui.heading("Unique keys");
            if ui.button("➕ Add unique key").clicked() {
                let name = ops::unique_name(&format!("ak_{tname}"), |n| t.unique_keys.iter().any(|k| k.name == n));
                t.unique_keys.push(Key::new(name));
            }
        });
        let mut remove = None;
        for (i, k) in t.unique_keys.iter_mut().enumerate() {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Constraint name:");
                    ui.text_edit_singleline(&mut k.name);
                    if ui.small_button("🗑").on_hover_text("Delete unique key").clicked() {
                        remove = Some(i);
                    }
                });
                column_set(ui, &cols, &mut k.columns);
            });
        }
        if let Some(i) = remove {
            t.unique_keys.remove(i);
        }

        ui.add_space(10.0);
        ui.separator();
        ui.horizontal(|ui| {
            ui.heading("Check constraints");
            if ui.button("➕ Add check").clicked() {
                let name = ops::unique_name(&format!("ck_{tname}"), |n| t.checks.iter().any(|k| k.name == n));
                t.checks.push(CheckConstraint { id: errol_core::new_id(), name, expression: String::new() });
            }
        });
        let mut remove = None;
        Grid::new("checks").num_columns(3).spacing([8.0, 4.0]).show(ui, |ui| {
            for (i, c) in t.checks.iter_mut().enumerate() {
                sized_text(ui, &mut c.name, 160.0, "name");
                sized_text(ui, &mut c.expression, 320.0, "e.g. price >= 0");
                if ui.small_button("🗑").clicked() {
                    remove = Some(i);
                }
                ui.end_row();
            }
        });
        if let Some(i) = remove {
            t.checks.remove(i);
        }
    });
}

fn indexes(ui: &mut Ui, d: &mut Diagram, id: Id, dialect: &dyn Dialect) {
    let Some(t) = d.table_mut(id) else { return };
    let cols: Vec<(Id, String)> = t.columns.iter().map(|c| (c.id, c.name.clone())).collect();
    let tname = t.name.clone();
    ui.horizontal(|ui| {
        if ui.button("➕ Add index").clicked() {
            let name = ops::unique_name(&format!("ix_{tname}"), |n| t.indexes.iter().any(|i| i.name == n));
            let mut idx = Index::new(name);
            if let Some((c, _)) = cols.first() {
                idx.columns.push(IndexColumn::column(*c));
            }
            t.indexes.push(idx);
        }
        ui.label(egui::RichText::new("Primary and unique keys already create their own indexes.").weak());
    });
    ui.add_space(4.0);
    let mut remove_index = None;
    ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        for (ii, idx) in t.indexes.iter_mut().enumerate() {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label("Name:");
                    ui.add(TextEdit::singleline(&mut idx.name).desired_width(200.0));
                    ui.checkbox(&mut idx.unique, "Unique");
                    ui.label("Method:");
                    let current = if idx.method.is_empty() { dialect.index_methods()[0].to_string() } else { idx.method.clone() };
                    egui::ComboBox::from_id_salt(("method", idx.id)).selected_text(current).show_ui(ui, |ui| {
                        for m in dialect.index_methods() {
                            let v = if *m == dialect.index_methods()[0] { String::new() } else { m.to_string() };
                            ui.selectable_value(&mut idx.method, v, *m);
                        }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("🗑 Delete index").clicked() {
                            remove_index = Some(ii);
                        }
                    });
                });
                ui.label("Elements:");
                let n = idx.columns.len();
                let mut action: Option<(usize, i32)> = None; // (index, -1 up / +1 down / 0 delete)
                Grid::new(("index_elems", idx.id)).num_columns(4).spacing([6.0, 3.0]).show(ui, |ui| {
                    for (ei, el) in idx.columns.iter_mut().enumerate() {
                        let label = match (el.column, &el.expression) {
                            (Some(c), _) => cols.iter().find(|x| x.0 == c).map(|x| x.1.clone()).unwrap_or("?".into()),
                            _ => "<expression>".into(),
                        };
                        egui::ComboBox::from_id_salt(("elem", idx.id, ei)).selected_text(label).width(160.0).show_ui(
                            ui,
                            |ui| {
                                for (cid, name) in &cols {
                                    if ui.selectable_label(el.column == Some(*cid), name).clicked() {
                                        el.column = Some(*cid);
                                        el.expression = None;
                                    }
                                }
                                if ui.selectable_label(el.column.is_none(), "<expression>").clicked() {
                                    el.column = None;
                                    el.expression.get_or_insert_with(String::new);
                                }
                            },
                        );
                        if el.column.is_none() {
                            opt_text(ui, &mut el.expression, 180.0, "e.g. lower(email)");
                        } else {
                            ui.label("");
                        }
                        ui.checkbox(&mut el.descending, "DESC");
                        ui.horizontal(|ui| {
                            if ui.add_enabled(ei > 0, egui::Button::new("⏶").small()).clicked() {
                                action = Some((ei, -1));
                            }
                            if ui.add_enabled(ei + 1 < n, egui::Button::new("⏷").small()).clicked() {
                                action = Some((ei, 1));
                            }
                            if ui.small_button("🗑").clicked() {
                                action = Some((ei, 0));
                            }
                        });
                        ui.end_row();
                    }
                });
                match action {
                    Some((i, -1)) => idx.columns.swap(i, i - 1),
                    Some((i, 1)) => idx.columns.swap(i, i + 1),
                    Some((i, _)) => {
                        idx.columns.remove(i);
                    }
                    None => {}
                }
                if ui.small_button("➕ Add element").clicked() {
                    let next = cols.iter().find(|(c, _)| !idx.columns.iter().any(|e| e.column == Some(*c)));
                    idx.columns.push(match next {
                        Some((c, _)) => IndexColumn::column(*c),
                        None => IndexColumn { column: None, expression: Some(String::new()), descending: false },
                    });
                }
                ui.horizontal(|ui| {
                    ui.label("Include:");
                    column_set(ui, &cols, &mut idx.include);
                });
                ui.horizontal(|ui| {
                    ui.label("Where:");
                    opt_text(ui, &mut idx.predicate, 360.0, "partial index predicate, e.g. deleted_at IS NULL");
                });
            });
            ui.add_space(4.0);
        }
        if t.indexes.is_empty() {
            ui.label("No indexes.");
        }
    });
    if let Some(i) = remove_index {
        t.indexes.remove(i);
    }
}
