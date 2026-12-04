//! Errol: desktop editor for physical database diagrams.

// Release builds on Windows are GUI applications: no console window.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod canvas;
mod dialogs;
mod history;
mod icons;
mod recent;
mod util;
mod welcome;

fn main() -> eframe::Result {
    let path = std::env::args_os().nth(1).map(std::path::PathBuf::from);
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Errol")
        // Lets Wayland and GNOME match the window to errol.desktop.
        .with_app_id("errol")
        .with_inner_size([1400.0, 860.0])
        .with_min_inner_size([640.0, 400.0]);
    match eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/errol.png")) {
        Ok(icon) => viewport = viewport.with_icon(icon),
        Err(e) => eprintln!("icon: {e}"),
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "Errol",
        options,
        Box::new(move |cc| Ok(Box::new(app::ErrolApp::new(cc, path)))),
    )
}
