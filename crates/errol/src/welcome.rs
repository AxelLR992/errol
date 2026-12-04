//! Welcome screen: shown at startup (and after File ▸ Close) to create a new
//! diagram, open a recent one or pick a file.

use std::path::PathBuf;

use egui::{Align, Color32, CursorIcon, Layout, RichText, Sense, Ui};

use crate::recent::{ago, RecentFiles};

pub enum WelcomeAction {
    New,
    Open,
    OpenRecent(PathBuf),
    Forget(PathBuf),
    ClearRecent,
}

const WIDTH: f32 = 620.0;

pub fn show(ui: &mut Ui, recent: &RecentFiles) -> Option<WelcomeAction> {
    let mut action = None;
    let width = WIDTH.min(ui.available_width() - 32.0);
    ui.vertical_centered(|ui| {
        ui.set_max_width(width);
        ui.add_space((ui.available_height() * 0.08).clamp(16.0, 72.0));

        ui.label(RichText::new(crate::app::APP_NAME).size(28.0).strong());
        ui.label(RichText::new("Physical data model diagrams").size(15.0).weak());
        ui.add_space(28.0);

        // Big actions.
        ui.columns(2, |cols| {
            if big_button(&mut cols[0], "🗋", "New diagram", "Start from an empty diagram", "Ctrl+N") {
                action = Some(WelcomeAction::New);
            }
            if big_button(&mut cols[1], "🗁", "Open file…", "Browse for a .errol.json file", "Ctrl+O") {
                action = Some(WelcomeAction::Open);
            }
        });
        ui.add_space(28.0);

        // Recent diagrams.
        ui.horizontal(|ui| {
            ui.label(RichText::new("Recent diagrams").size(16.0).strong());
            if !recent.files.is_empty() {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.link("Clear list").on_hover_text("Forget all recent diagrams (files are not deleted)").clicked() {
                        action = Some(WelcomeAction::ClearRecent);
                    }
                });
            }
        });
        ui.separator();
        if recent.files.is_empty() {
            ui.add_space(12.0);
            ui.label(RichText::new("Diagrams you open or save will appear here.").weak());
        } else {
            egui::ScrollArea::vertical().max_height(ui.available_height() - 48.0).show(ui, |ui| {
                for f in &recent.files {
                    if let Some(a) = recent_row(ui, f) {
                        action = Some(a);
                    }
                }
            });
        }
        ui.add_space(16.0);
        ui.label(RichText::new("Tip: you can also drop a diagram file onto this window.").weak());
    });
    action
}

fn big_button(ui: &mut Ui, icon: &str, title: &str, subtitle: &str, shortcut: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 84.0), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let v = ui.visuals();
    let (fill, stroke) = if resp.hovered() {
        (v.selection.bg_fill.gamma_multiply(0.35), v.selection.stroke)
    } else {
        (v.faint_bg_color, v.widgets.noninteractive.bg_stroke)
    };
    let p = ui.painter();
    p.rect(rect, 8.0, fill, stroke, egui::StrokeKind::Inside);
    let text = v.strong_text_color();
    let weak = v.weak_text_color();
    let x = rect.left() + 20.0;
    p.text(egui::pos2(x, rect.center().y), egui::Align2::LEFT_CENTER, icon, egui::FontId::proportional(30.0), text);
    p.text(egui::pos2(x + 48.0, rect.top() + 22.0), egui::Align2::LEFT_TOP, title, egui::FontId::proportional(17.0), text);
    p.text(egui::pos2(x + 48.0, rect.top() + 46.0), egui::Align2::LEFT_TOP, subtitle, egui::FontId::proportional(12.5), weak);
    p.text(rect.right_top() + egui::vec2(-12.0, 10.0), egui::Align2::RIGHT_TOP, shortcut, egui::FontId::proportional(11.0), weak);
    resp.clicked()
}

fn recent_row(ui: &mut Ui, f: &crate::recent::RecentFile) -> Option<WelcomeAction> {
    let exists = f.path.exists();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 46.0), Sense::click());
    let v = ui.visuals().clone();
    // The "forget" button, drawn on hover at the right edge.
    let x_rect = egui::Rect::from_center_size(rect.right_center() - egui::vec2(18.0, 0.0), egui::vec2(22.0, 22.0));
    let pointer = ui.ctx().pointer_hover_pos();
    let over_x = resp.hovered() && pointer.is_some_and(|p| x_rect.contains(p));

    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(rect, 6.0, v.selection.bg_fill.gamma_multiply(0.25));
    }
    let name_color = if exists { v.strong_text_color() } else { v.weak_text_color() };
    let x = rect.left() + 12.0;
    let name = if f.name.is_empty() { "Untitled" } else { &f.name };
    p.text(egui::pos2(x, rect.top() + 7.0), egui::Align2::LEFT_TOP, name, egui::FontId::proportional(15.0), name_color);
    let path = f.path.display().to_string();
    let path_color = if exists { v.weak_text_color() } else { Color32::from_rgb(190, 70, 60) };
    // Leave room for the date / forget button on the right.
    let max_chars = ((rect.width() - 150.0) / 6.4).max(10.0) as usize;
    let path_text = if exists {
        ellipsize_start(&path, max_chars)
    } else {
        format!("{}   (file not found)", ellipsize_start(&path, max_chars.saturating_sub(19).max(10)))
    };
    p.text(
        egui::pos2(x, rect.top() + 27.0),
        egui::Align2::LEFT_TOP,
        path_text,
        egui::FontId::proportional(12.0),
        path_color,
    );
    if resp.hovered() {
        let c = if over_x { v.strong_text_color() } else { v.weak_text_color() };
        if over_x {
            p.rect_filled(x_rect, 4.0, v.widgets.hovered.bg_fill);
        }
        p.text(x_rect.center(), egui::Align2::CENTER_CENTER, "✕", egui::FontId::proportional(14.0), c);
    } else {
        p.text(
            rect.right_center() - egui::vec2(12.0, 0.0),
            egui::Align2::RIGHT_CENTER,
            ago(f.opened),
            egui::FontId::proportional(12.0),
            v.weak_text_color(),
        );
    }

    let resp = if over_x {
        resp.on_hover_text("Remove from the list (the file is not deleted)")
    } else {
        resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(&path)
    };
    if resp.clicked() {
        return Some(if over_x { WelcomeAction::Forget(f.path.clone()) } else { WelcomeAction::OpenRecent(f.path.clone()) });
    }
    None
}

/// Shortens a long path from the left: "…/projects/sales/model.errol.json".
fn ellipsize_start(s: &str, max: usize) -> String {
    let n = s.chars().count();
    if n <= max {
        return s.to_string();
    }
    let tail: String = s.chars().skip(n - max + 1).collect();
    format!("…{tail}")
}
