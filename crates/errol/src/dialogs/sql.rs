//! "Generate Database" dialog: script options, preview, copy and save.

use egui::{Context, ScrollArea, TextEdit};
use errol_core::dialect::SqlOptions;
use errol_core::Diagram;

pub struct SqlDialog {
    pub options: SqlOptions,
}

pub enum SqlDialogResult {
    Open,
    Closed,
    /// Save the given script to a file.
    Save(String),
}

impl SqlDialog {
    pub fn new() -> Self {
        SqlDialog { options: SqlOptions::default() }
    }

    pub fn show(&mut self, ctx: &Context, d: &Diagram) -> SqlDialogResult {
        let dialect = errol_core::dialect::get(&d.dbms);
        let script = dialect.generate_script(d, &self.options);
        let mut open = true;
        let mut result = SqlDialogResult::Open;
        egui::Window::new(format!("Generate Database - {}", dialect.name()))
            .id(egui::Id::unique("sql_dialog"))
            .open(&mut open)
            .default_size([760.0, 560.0])
            .collapsible(false)
            .show(ctx, |ui| {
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
