//! Physical Data Diagrams: desktop editor for physical database diagrams.

mod app;
mod canvas;
mod dialogs;
mod history;
mod icons;
mod util;

fn main() -> eframe::Result {
    let path = std::env::args_os().nth(1).map(std::path::PathBuf::from);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Physical Data Diagrams")
            .with_inner_size([1400.0, 860.0])
            .with_min_inner_size([640.0, 400.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Physical Data Diagrams",
        options,
        Box::new(move |cc| Ok(Box::new(app::PddApp::new(cc, path)))),
    )
}
