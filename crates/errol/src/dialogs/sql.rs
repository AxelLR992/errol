//! "Generate Database" dialog: script options, preview, copy and save.

use egui::{Context, ScrollArea, TextEdit};
use errol_core::dialect::SqlOptions;
use errol_core::{Diagram, Id, ObjectKind};

use std::collections::HashSet;

pub struct SqlDialog {
    pub options: SqlOptions,
    /// Tables and references selected when the dialog was opened.
    selection: HashSet<Id>,
    /// Generate only `selection` instead of the whole diagram.
    use_selection: bool,
}

pub enum SqlDialogResult {
    Open,
    Closed,
    /// Save the given script to a file.
    Save(String),
}

impl SqlDialog {
    pub fn new() -> Self {
        SqlDialog { options: SqlOptions::default(), selection: HashSet::new(), use_selection: false }
    }

    /// Remembers the tables and references of `selection` (shapes have no
    /// SQL), and whether to start with "Selection" as the scope.
    pub fn set_selection(&mut self, d: &Diagram, selection: &HashSet<Id>, use_it: bool) {
        self.selection = selection
            .iter()
            .copied()
            .filter(|id| matches!(d.kind_of(*id), Some(ObjectKind::Table | ObjectKind::Reference)))
            .collect();
        self.use_selection = use_it && !self.selection.is_empty();
    }

    pub fn show(&mut self, ctx: &Context, d: &Diagram) -> SqlDialogResult {
        let dialect = errol_core::dialect::get(&d.dbms);
        // Objects deleted since the dialog was opened drop out of the selection.
        self.selection.retain(|id| d.kind_of(*id).is_some());
        if self.selection.is_empty() {
            self.use_selection = false;
        }
        let options = SqlOptions {
            scope: self.use_selection.then(|| self.selection.clone()),
            ..self.options.clone()
        };
        let script = dialect.generate_script(d, &options);
        let count = |k: ObjectKind| self.selection.iter().filter(|id| d.kind_of(**id) == Some(k)).count();
        let plural = |n: usize, w: &str| format!("{n} {w}{}", if n == 1 { "" } else { "s" });
        let selection_label = format!(
            "Selection ({}, {})",
            plural(count(ObjectKind::Table), "table"),
            plural(count(ObjectKind::Reference), "reference")
        );
        let mut open = true;
        let mut result = SqlDialogResult::Open;
        egui::Window::new(format!("Generate Database - {}", dialect.name()))
            .id(egui::Id::unique("sql_dialog"))
            .open(&mut open)
            .default_size([760.0, 560.0])
            .collapsible(false)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Generate:");
                    ui.radio_value(&mut self.use_selection, false, "Whole diagram");
                    ui.add_enabled_ui(!self.selection.is_empty(), |ui| {
                        ui.radio_value(&mut self.use_selection, true, selection_label)
                            .on_hover_text("Only the selected tables and references. A selected reference is generated even if its tables are not selected.")
                            .on_disabled_hover_text("Select tables or references on the diagram first");
                    });
                });
                let o = &mut self.options;
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut o.drop_tables, "DROP TABLE IF EXISTS");
                    ui.checkbox(&mut o.create_schemas, "CREATE SCHEMA");
                    ui.checkbox(&mut o.if_not_exists, "IF NOT EXISTS");
                    ui.checkbox(&mut o.comments, "Comments");
                    ui.checkbox(&mut o.indexes, "Indexes");
                    ui.checkbox(&mut o.foreign_keys, "Foreign keys");
                    ui.checkbox(&mut o.quote_all, "Quote all identifiers");
                    ui.checkbox(&mut o.transaction, "Transaction (BEGIN/COMMIT)");
                });
                ui.horizontal(|ui| {
                    if ui.button("💾 Save script…").clicked() {
                        result = SqlDialogResult::Save(script.clone());
                    }
                    if ui.button("Copy to clipboard").clicked() {
                        ui.ctx().copy_text(script.clone());
                    }
                    ui.label(egui::RichText::new(format!("{} lines", script.lines().count())).weak());
                });
                ui.separator();
                ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                    ui.add(TextEdit::multiline(&mut script.as_str()).code_editor().desired_width(f32::INFINITY));
                });
            });
        if !open {
            result = SqlDialogResult::Closed;
        }
        result
    }
}
