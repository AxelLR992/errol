//! Property sheets and other dialogs.

pub mod diagram;
mod reference;
mod shape;
pub mod sql;
mod table;

use egui::{Context, Id as EId, Ui};
use errol_core::dialect::{Dialect, TypeCategory, TypeParams};
use errol_core::revert::Revert;
use errol_core::{DataType, Diagram, Id, ObjectKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableTab {
    General,
    Columns,
    Keys,
    Indexes,
    Preview,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefTab {
    General,
    Joins,
    Integrity,
    Preview,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SheetKind {
    Table(Id, TableTab),
    Reference(Id, RefTab),
    Shape(Id),
    Diagram,
}

/// An open property sheet. Edits apply immediately (the diagram updates while
/// typing); OK closes the sheet and Cancel reverts exactly the changes made in
/// it, leaving changes made elsewhere in the meantime untouched.
pub struct Sheet {
    pub kind: SheetKind,
    changes: Revert,
}

impl Sheet {
    pub fn open(d: &Diagram, target: Option<Id>) -> Option<Sheet> {
        let kind = match target {
            None => SheetKind::Diagram,
            Some(id) => match d.kind_of(id)? {
                ObjectKind::Table => SheetKind::Table(id, TableTab::General),
                ObjectKind::Reference => SheetKind::Reference(id, RefTab::General),
                ObjectKind::Shape => SheetKind::Shape(id),
            },
        };
        Some(Sheet { kind, changes: Revert::default() })
    }
}

/// Shows the sheet; returns false when it was closed.
pub fn show_sheet(ctx: &Context, sheet: &mut Sheet, d: &mut Diagram) -> bool {
    let dialect = errol_core::dialect::get(&d.dbms);
    let (title, id) = match sheet.kind {
        SheetKind::Table(id, _) => match d.table(id) {
            Some(t) => (format!("Table Properties - {}", t.name), id.to_string()),
            None => return false,
        },
        SheetKind::Reference(id, _) => match d.reference(id) {
            Some(r) => (format!("Reference Properties - {}", r.name), id.to_string()),
            None => return false,
        },
        SheetKind::Shape(id) => match d.shape(id) {
            Some(s) => (format!("{} Properties", s.kind.label()), id.to_string()),
            None => return false,
        },
        SheetKind::Diagram => ("Diagram Properties".to_string(), "diagram".into()),
    };
    let mut open = true;
    let mut close = false;
    let mut cancel = false;
    let before = d.clone();
    let (w, h) = match sheet.kind {
        SheetKind::Table(..) => (860.0, 480.0),
        SheetKind::Reference(..) => (560.0, 380.0),
        _ => (440.0, 360.0),
    };
    egui::Window::new(title)
        .id(EId::unique(("sheet", id)))
        .open(&mut open)
        .default_size([w, h])
        .min_width(380.0)
        .resizable(true)
        .collapsible(false)
        .show(ctx, |ui| {
            egui::Panel::bottom("sheet_buttons").show_separator_line(true).show(ui, |ui| {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Cancel").on_hover_text("Discard the changes made in this window").clicked() {
                            cancel = true;
                        }
                        if ui.button("   OK   ").clicked() {
                            close = true;
                        }
                    });
                });
            });
            egui::CentralPanel::no_frame().show(ui, |ui| match &mut sheet.kind {
                SheetKind::Table(id, tab) => table::show(ui, d, *id, tab, dialect),
                SheetKind::Reference(id, tab) => reference::show(ui, d, *id, tab, dialect),
                SheetKind::Shape(id) => shape::show(ui, d, *id),
                SheetKind::Diagram => diagram::show(ui, d),
            });
        });
    // Remember what this sheet changed during this frame.
    sheet.changes.record(&before, d);
    if cancel {
        std::mem::take(&mut sheet.changes).apply(d);
        return false;
    }
    open && !close
}

/// Tab strip.
fn tabs<T: PartialEq + Copy>(ui: &mut Ui, current: &mut T, items: &[(T, &str)]) {
    ui.horizontal(|ui| {
        for (t, label) in items {
            ui.selectable_value(current, *t, *label);
        }
    });
    ui.separator();
}

/// Read-only SQL preview with a copy button.
fn sql_preview(ui: &mut Ui, sql: &str) {
    if ui.button("Copy to clipboard").clicked() {
        ui.ctx().copy_text(sql.to_string());
    }
    egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
        ui.add(egui::TextEdit::multiline(&mut &*sql).code_editor().desired_width(f32::INFINITY));
    });
}

/// Data type editor: free text plus a menu with the dialect's types by category.
pub fn type_picker(ui: &mut Ui, dt: &mut DataType, dialect: &dyn Dialect, width: f32) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        changed |= ui
            .add(egui::TextEdit::singleline(&mut dt.name).desired_width(width).hint_text("type"))
            .changed();
        ui.menu_button("▾", |ui| {
            let mut categories: Vec<TypeCategory> = Vec::new();
            for t in dialect.data_types() {
                if !categories.contains(&t.category) {
                    categories.push(t.category);
                }
            }
            for cat in categories {
                ui.menu_button(cat.label(), |ui| {
                    for t in dialect.data_types().iter().filter(|t| t.category == cat) {
                        if ui.button(t.name).clicked() {
                            dt.name = t.name.to_string();
                            match t.params {
                                TypeParams::None => {
                                    dt.length = None;
                                    dt.scale = None;
                                }
                                TypeParams::Length | TypeParams::Precision => dt.scale = None,
                                TypeParams::PrecisionScale => {}
                            }
                            changed = true;
                            ui.close();
                        }
                    }
                });
            }
        });
    });
    changed
}

/// Which parameters the type accepts: (length/precision, scale).
pub fn type_param_flags(dt: &DataType, dialect: &dyn Dialect) -> (bool, bool) {
    match dialect.type_info(&dt.name).map(|t| t.params) {
        Some(TypeParams::None) => (false, false),
        Some(TypeParams::Length) | Some(TypeParams::Precision) => (true, false),
        Some(TypeParams::PrecisionScale) | None => (true, true),
    }
}
