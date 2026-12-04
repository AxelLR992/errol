//! Application shell: menus, toolbar, panels, shortcuts, files and dialogs.

use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;

use egui::{Key, KeyboardShortcut, Modifiers, RichText, Ui};
use errol_core::check::{check_model, Issue, Severity};
use errol_core::geom::{Point, Rect as DRect};
use errol_core::scene::{self, Layout};
use errol_core::{io, ops, Diagram, Id};

use crate::canvas::{self, CanvasAction, CanvasCtx, CanvasState};
use crate::dialogs::sql::{SqlDialog, SqlDialogResult};
use crate::dialogs::{self, Sheet};
use crate::history::History;
use crate::icons::{tool_button, Tool};
use crate::recent::RecentFiles;
use crate::welcome::{self, WelcomeAction};

pub const APP_NAME: &str = "Errol";

/// Something that would discard unsaved changes.
#[derive(Debug, Clone)]
enum Pending {
    New,
    Open(Option<PathBuf>),
    /// Close the diagram and go back to the welcome screen.
    Close,
    Quit,
}

#[derive(Debug, Clone, Copy)]
enum Align {
    Left,
    HCenter,
    Right,
    Top,
    VMiddle,
    Bottom,
}

pub struct ErrolApp {
    diagram: Diagram,
    path: Option<PathBuf>,
    saved: Diagram,
    history: History,

    selection: HashSet<Id>,
    tool: Tool,
    canvas: CanvasState,
    clipboard: Option<Diagram>,
    paste_count: u32,

    sheet: Option<Sheet>,
    sql_dialog: Option<SqlDialog>,
    issues: Option<Vec<Issue>>,
    confirm: Option<Pending>,
    error: Option<String>,
    show_about: bool,
    show_browser: bool,
    browser_filter: String,
    status: String,
    title: String,
    allow_close: bool,
    /// Layout of the diagram it was computed for (recomputed on change only).
    layout_cache: Option<(Diagram, Rc<Layout>)>,
    route_cache: scene::RouteCache,
    /// The welcome screen is shown instead of the editor.
    welcome: bool,
    recent: RecentFiles,
}

impl ErrolApp {
    pub fn new(cc: &eframe::CreationContext<'_>, path: Option<PathBuf>) -> Self {
        cc.egui_ctx.set_theme(egui::Theme::Light);
        let diagram = Diagram::default();
        let mut app = ErrolApp {
            saved: diagram.clone(),
            history: History::new(&diagram),
            diagram,
            path: None,
            selection: HashSet::new(),
            tool: Tool::Pointer,
            canvas: CanvasState::default(),
            clipboard: None,
            paste_count: 0,
            sheet: None,
            sql_dialog: None,
            issues: None,
            confirm: None,
            error: None,
            show_about: false,
            show_browser: true,
            browser_filter: String::new(),
            status: "Ready. Pick a tool in the toolbox, or double-click an object to edit it.".into(),
            title: String::new(),
            allow_close: false,
            layout_cache: None,
            route_cache: scene::RouteCache::default(),
            welcome: true,
            recent: RecentFiles::load(),
        };
        if let Some(p) = path {
            app.open_path(p);
        }
        app
    }

    fn layout(&mut self) -> Rc<Layout> {
        match &self.layout_cache {
            Some((d, l)) if *d == self.diagram => l.clone(),
            _ => {
                let l = Rc::new(scene::layout_cached(&self.diagram, &mut self.route_cache));
                self.layout_cache = Some((self.diagram.clone(), l.clone()));
                l
            }
        }
    }

    fn dirty(&self) -> bool {
        self.diagram != self.saved
    }

    fn dialect(&self) -> &'static dyn errol_core::Dialect {
        errol_core::dialect::get(&self.diagram.dbms)
    }

    fn file_name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled".into())
    }

    /// Base name for exported files.
    fn export_stem(&self) -> String {
        let n = self.file_name();
        let n = n.strip_suffix(".errol.json")
            .or_else(|| n.strip_suffix(".pdd.json"))
            .or_else(|| n.strip_suffix(".json")).unwrap_or(&n).to_string();
        if self.path.is_none() {
            self.diagram.name.replace(|c: char| !c.is_alphanumeric() && c != '-' && c != '_', "_")
        } else {
            n
        }
    }

    // ------------------------------------------------------------------
    // Documents
    // ------------------------------------------------------------------

    fn load_diagram(&mut self, mut d: Diagram, path: Option<PathBuf>) {
        // Older files may hold parameters their type does not take (`text(255)`).
        let dialect = errol_core::dialect::get(&d.dbms);
        for c in d.tables.iter_mut().flat_map(|t| t.columns.iter_mut()) {
            errol_core::dialect::fit_type_params(&mut c.data_type, dialect);
        }
        self.saved = d.clone();
        self.history = History::new(&d);
        self.diagram = d;
        self.path = path;
        self.selection.clear();
        self.sheet = None;
        self.issues = None;
        self.tool = Tool::Pointer;
        self.canvas = CanvasState::default();
        self.canvas.auto_fit = true;
        self.welcome = false;
    }

    fn request(&mut self, p: Pending) {
        if self.dirty() {
            self.confirm = Some(p);
        } else {
            self.perform(p);
        }
    }

    fn perform(&mut self, p: Pending) {
        match p {
            Pending::New => {
                self.load_diagram(Diagram::default(), None);
                self.canvas.auto_fit = false;
                self.status = "New diagram.".into();
            }
            Pending::Open(path) => {
                let path = path.or_else(|| {
                    rfd::FileDialog::new()
                        .add_filter("Errol diagram", &["json"])
                        .add_filter("All files", &["*"])
                        .pick_file()
                });
                if let Some(path) = path {
                    self.open_path(path);
                }
            }
            Pending::Close => {
                self.load_diagram(Diagram::default(), None);
                self.welcome = true;
                self.status = "Ready.".into();
            }
            Pending::Quit => {
                self.allow_close = true;
            }
        }
    }

    fn open_path(&mut self, path: PathBuf) {
        if !path.exists() && self.recent.files.iter().any(|f| f.path == path) {
            self.recent.remove(&path);
            self.error = Some(format!("{} no longer exists. It was removed from the recent diagrams.", path.display()));
            return;
        }
        match io::load(&path) {
            Ok(d) => {
                self.status = format!("Opened {}", path.display());
                self.recent.touch(&path, &d.name);
                self.load_diagram(d, Some(path));
            }
            Err(e) => self.error = Some(e),
        }
    }

    /// Saves; returns false if cancelled or failed.
    fn save(&mut self, save_as: bool) -> bool {
        let path = match (&self.path, save_as) {
            (Some(p), false) => Some(p.clone()),
            _ => rfd::FileDialog::new()
                .add_filter("Errol diagram", &["json"])
                .set_file_name(format!("{}.{}", self.export_stem(), io::FILE_EXTENSION))
                .save_file(),
        };
        let Some(path) = path else { return false };
        match io::save(&self.diagram, &path) {
            Ok(()) => {
                self.saved = self.diagram.clone();
                self.status = format!("Saved {}", path.display());
                self.recent.touch(&path, &self.diagram.name);
                self.path = Some(path);
                true
            }
            Err(e) => {
                self.error = Some(e);
                false
            }
        }
    }

    fn save_bytes(&mut self, what: &str, ext: &str, bytes: impl FnOnce() -> Result<Vec<u8>, String>) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter(what, &[ext])
            .set_file_name(format!("{}.{ext}", self.export_stem()))
            .save_file()
        else {
            return;
        };
        match bytes().and_then(|b| io::write_atomic(&path, &b)) {
            Ok(()) => self.status = format!("Exported {}", path.display()),
            Err(e) => self.error = Some(e),
        }
    }

    fn export_svg(&mut self) {
        let svg = errol_core::export::svg::to_svg(&self.diagram);
        self.save_bytes("SVG image", "svg", || Ok(svg.into_bytes()));
    }

    fn export_png(&mut self, scale: f32) {
        let d = self.diagram.clone();
        self.save_bytes("PNG image", "png", || errol_core::export::png::to_png(&d, scale));
    }

    fn export_sql(&mut self, script: Option<String>) {
        let script = script.unwrap_or_else(|| {
            self.dialect().generate_script(&self.diagram, &errol_core::dialect::SqlOptions::default())
        });
        self.save_bytes("SQL script", "sql", || Ok(script.into_bytes()));
    }

    // ------------------------------------------------------------------
    // Editing commands
    // ------------------------------------------------------------------

    fn delete_selection(&mut self) {
        if self.selection.is_empty() {
            return;
        }
        let n = self.selection.len();
        ops::delete_objects(&mut self.diagram, &self.selection);
        self.selection.clear();
        self.status = format!("Deleted {n} object(s).");
    }

    fn copy(&mut self, ctx: &egui::Context) {
        if self.selection.is_empty() {
            return;
        }
        let frag = ops::extract(&self.diagram, &self.selection);
        ctx.copy_text(io::to_json(&frag));
        self.clipboard = Some(frag);
        self.paste_count = 0;
        self.status = format!("Copied {} object(s).", self.selection.len());
    }

    fn paste(&mut self, from_system: Option<&str>) {
        let frag = from_system
            .and_then(|s| io::from_json(s).ok())
            .or_else(|| self.clipboard.clone());
        let Some(frag) = frag else { return };
        self.paste_count += 1;
        let off = 20.0 * self.paste_count as f32;
        let ids = ops::paste(&mut self.diagram, &frag, Point::new(off, off));
        self.status = format!("Pasted {} object(s).", ids.len());
        self.selection = ids.into_iter().collect();
    }

    fn duplicate(&mut self) {
        if self.selection.is_empty() {
            return;
        }
        let frag = ops::extract(&self.diagram, &self.selection);
        let ids = ops::paste(&mut self.diagram, &frag, Point::new(20.0, 20.0));
        self.selection = ids.into_iter().collect();
    }

    fn select_all(&mut self) {
        let d = &self.diagram;
        self.selection = d
            .tables
            .iter()
            .map(|t| t.id)
            .chain(d.references.iter().map(|r| r.id))
            .chain(d.shapes.iter().map(|s| s.id))
            .collect();
    }

    fn reorder(&mut self, front: bool) {
        fn reorder<T>(v: &mut Vec<T>, front: bool, is_sel: impl Fn(&T) -> bool) {
            let (mut rest, mut sel): (Vec<T>, Vec<T>) = v.drain(..).partition(|x| !is_sel(x));
            if front {
                rest.append(&mut sel);
                *v = rest;
            } else {
                sel.append(&mut rest);
                *v = sel;
            }
        }
        let sel = &self.selection;
        reorder(&mut self.diagram.shapes, front, |s| sel.contains(&s.id));
        reorder(&mut self.diagram.tables, front, |t| sel.contains(&t.id));
    }

    /// Returns references to automatic routing: the selected ones, or all.
    fn reset_routes(&mut self, all: bool) {
        let mut n = 0;
        for r in self.diagram.references.iter_mut().filter(|r| all || self.selection.contains(&r.id)) {
            if !r.waypoints.is_empty() {
                r.waypoints.clear();
                n += 1;
            }
        }
        self.status = format!("{n} reference route(s) reset to automatic.");
    }

    fn set_table_color(&mut self, c: errol_core::Color) {
        for t in self.diagram.tables.iter_mut().filter(|t| self.selection.contains(&t.id)) {
            t.color = c;
        }
    }

    fn nudge(&mut self, dx: f32, dy: f32) {
        let step = if self.diagram.display.snap_to_grid { self.diagram.display.grid_size } else { 1.0 };
        ops::move_objects(&mut self.diagram, &self.selection.clone(), Point::new(dx * step, dy * step));
    }

    fn align(&mut self, layout: &Layout, how: Align) {
        let rects: Vec<(Id, DRect)> = self
            .selection
            .iter()
            .filter_map(|id| layout.table_rect(*id).or_else(|| self.diagram.shape(*id).map(|s| s.rect)).map(|r| (*id, r)))
            .collect();
        if rects.len() < 2 {
            self.status = "Select at least two tables or shapes to align.".into();
            return;
        }
        let min_x = rects.iter().map(|r| r.1.x).fold(f32::MAX, f32::min);
        let max_x = rects.iter().map(|r| r.1.x + r.1.w).fold(f32::MIN, f32::max);
        let min_y = rects.iter().map(|r| r.1.y).fold(f32::MAX, f32::min);
        let max_y = rects.iter().map(|r| r.1.y + r.1.h).fold(f32::MIN, f32::max);
        for (id, r) in rects {
            let delta = match how {
                Align::Left => Point::new(min_x - r.x, 0.0),
                Align::Right => Point::new(max_x - (r.x + r.w), 0.0),
                Align::HCenter => Point::new((min_x + max_x) / 2.0 - r.center().x, 0.0),
                Align::Top => Point::new(0.0, min_y - r.y),
                Align::Bottom => Point::new(0.0, max_y - (r.y + r.h)),
                Align::VMiddle => Point::new(0.0, (min_y + max_y) / 2.0 - r.center().y),
            };
            ops::move_objects(&mut self.diagram, &HashSet::from([id]), delta);
        }
    }

    fn open_sheet(&mut self, target: Option<Id>) {
        self.sheet = Sheet::open(&self.diagram, target);
    }

    fn run_check(&mut self) {
        let issues = check_model(&self.diagram, self.dialect());
        let errors = issues.iter().filter(|i| i.severity == Severity::Error).count();
        self.status = format!("Check model: {errors} error(s), {} warning(s).", issues.len() - errors);
        self.issues = Some(issues);
    }

    fn select_and_show(&mut self, id: Id, layout: &Layout) {
        self.selection = HashSet::from([id]);
        let r = layout
            .table_rect(id)
            .or_else(|| self.diagram.shape(id).map(|s| s.rect))
            .or_else(|| {
                layout.references.get(&id).map(|rl| {
                    rl.points.iter().fold(DRect::new(rl.points[0].x, rl.points[0].y, 0.0, 0.0), |a, p| {
                        a.union(&DRect::new(p.x, p.y, 0.0, 0.0))
                    })
                })
            });
        if let Some(r) = r {
            let visible = {
                let a = self.canvas.to_diagram(self.canvas.rect.min);
                let b = self.canvas.to_diagram(self.canvas.rect.max);
                DRect::from_points(a, b)
            };
            if !visible.contains_rect(&r) {
                self.canvas.center_on(r);
            }
        }
    }

    fn zoom_fit(&mut self, layout: &Layout) {
        if let Some(b) = layout.bounds(&self.diagram) {
            self.canvas.fit(b);
        }
    }

    // ------------------------------------------------------------------
    // Input
    // ------------------------------------------------------------------

    fn shortcuts(&mut self, ctx: &egui::Context, layout: &Layout) {
        let sc = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(m, k)));
        let cmd = Modifiers::COMMAND;
        let cmd_shift = Modifiers::COMMAND | Modifiers::SHIFT;

        if sc(cmd, Key::N) {
            self.request(Pending::New);
        }
        if sc(cmd, Key::O) {
            self.request(Pending::Open(None));
        }
        if sc(cmd, Key::W) {
            self.request(Pending::Close);
        }
        if sc(cmd_shift, Key::S) {
            self.save(true);
        } else if sc(cmd, Key::S) {
            self.save(false);
        }
        if sc(cmd, Key::G) {
            self.open_sql_dialog(false);
        }
        if sc(Modifiers::NONE, Key::F4) {
            self.run_check();
        }

        // The rest only applies when no text field has the keyboard focus.
        let text_focus = ctx.text_edit_focused();
        let modal_open = self.confirm.is_some() || self.error.is_some();
        if text_focus || modal_open {
            return;
        }
        if sc(cmd_shift, Key::Z) || sc(cmd, Key::Y) {
            self.history.redo(&mut self.diagram);
        } else if sc(cmd, Key::Z) {
            self.history.undo(&mut self.diagram);
        }
        if sc(cmd, Key::A) {
            self.select_all();
        }
        if sc(cmd, Key::D) {
            self.duplicate();
        }
        if sc(Modifiers::NONE, Key::Delete) || sc(Modifiers::NONE, Key::Backspace) {
            self.delete_selection();
        }
        if sc(Modifiers::NONE, Key::Escape) {
            if self.tool != Tool::Pointer {
                self.tool = Tool::Pointer;
            } else {
                self.selection.clear();
            }
        }
        if sc(Modifiers::NONE, Key::T) {
            self.tool = Tool::Table;
        }
        if sc(Modifiers::NONE, Key::R) {
            self.tool = Tool::Reference;
        }
        if sc(cmd, Key::Equals) || sc(cmd, Key::Plus) {
            self.canvas.zoom_center(1.25);
        }
        if sc(cmd, Key::Minus) {
            self.canvas.zoom_center(0.8);
        }
        if sc(cmd, Key::Num0) {
            self.zoom_fit(layout);
        }
        if sc(cmd, Key::Num1) {
            self.canvas.zoom_center(1.0 / self.canvas.zoom);
        }
        if sc(Modifiers::NONE, Key::Enter) && self.selection.len() == 1 {
            let id = *self.selection.iter().next().unwrap();
            self.open_sheet(Some(id));
        }
        for (k, dx, dy) in [(Key::ArrowLeft, -1.0, 0.0), (Key::ArrowRight, 1.0, 0.0), (Key::ArrowUp, 0.0, -1.0), (Key::ArrowDown, 0.0, 1.0)] {
            if sc(Modifiers::NONE, k) {
                self.nudge(dx, dy);
            }
        }
        // Clipboard: egui turns Ctrl+C/X/V into dedicated events.
        let events = ctx.input(|i| i.events.clone());
        for e in events {
            match e {
                egui::Event::Copy => self.copy(ctx),
                egui::Event::Cut => {
                    self.copy(ctx);
                    self.delete_selection();
                }
                egui::Event::Paste(text) => self.paste(Some(&text)),
                _ => {}
            }
        }
    }

    // ------------------------------------------------------------------
    // UI
    // ------------------------------------------------------------------

    fn menu_bar(&mut self, ui: &mut Ui, layout: &Layout) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui.add(egui::Button::new("New").shortcut_text("Ctrl+N")).clicked() {
                    self.request(Pending::New);
                }
                if ui.add(egui::Button::new("Open…").shortcut_text("Ctrl+O")).clicked() {
                    self.request(Pending::Open(None));
                }
                self.recent_menu(ui);
                if ui.add(egui::Button::new("Close").shortcut_text("Ctrl+W")).on_hover_text("Close the diagram and go back to the welcome screen").clicked() {
                    self.request(Pending::Close);
                }
                ui.separator();
                if ui.add(egui::Button::new("Save").shortcut_text("Ctrl+S")).clicked() {
                    self.save(false);
                }
                if ui.add(egui::Button::new("Save as…").shortcut_text("Ctrl+Shift+S")).clicked() {
                    self.save(true);
                }
                ui.separator();
                ui.menu_button("Export", |ui| {
                    if ui.button("SVG image…").clicked() {
                        self.export_svg();
                        ui.close();
                    }
                    ui.menu_button("PNG image", |ui| {
                        for s in [1.0, 2.0, 3.0] {
                            if ui.button(format!("{}× resolution…", s)).clicked() {
                                self.export_png(s);
                                ui.close();
                            }
                        }
                    });
                    if ui.button("SQL script…").clicked() {
                        self.export_sql(None);
                        ui.close();
                    }
                });
                ui.separator();
                if ui.button("Quit").clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            ui.menu_button("Edit", |ui| {
                if ui.add_enabled(self.history.can_undo(&self.diagram), egui::Button::new("Undo").shortcut_text("Ctrl+Z")).clicked() {
                    self.history.undo(&mut self.diagram);
                }
                if ui.add_enabled(self.history.can_redo(), egui::Button::new("Redo").shortcut_text("Ctrl+Y")).clicked() {
                    self.history.redo(&mut self.diagram);
                }
                ui.separator();
                let has_sel = !self.selection.is_empty();
                if ui.add_enabled(has_sel, egui::Button::new("Cut").shortcut_text("Ctrl+X")).clicked() {
                    self.copy(ui.ctx());
                    self.delete_selection();
                }
                if ui.add_enabled(has_sel, egui::Button::new("Copy").shortcut_text("Ctrl+C")).clicked() {
                    self.copy(ui.ctx());
                }
                if ui.add_enabled(self.clipboard.is_some(), egui::Button::new("Paste").shortcut_text("Ctrl+V")).clicked() {
                    self.paste(None);
                }
                if ui.add_enabled(has_sel, egui::Button::new("Duplicate").shortcut_text("Ctrl+D")).clicked() {
                    self.duplicate();
                }
                if ui.add_enabled(has_sel, egui::Button::new("Delete").shortcut_text("Del")).clicked() {
                    self.delete_selection();
                }
                ui.separator();
                if ui.add(egui::Button::new("Select all").shortcut_text("Ctrl+A")).clicked() {
                    self.select_all();
                }
                let single = (self.selection.len() == 1).then(|| *self.selection.iter().next().unwrap());
                if ui.add_enabled(single.is_some(), egui::Button::new("Properties…").shortcut_text("Enter")).clicked() {
                    self.open_sheet(single);
                }
            });
            ui.menu_button("View", |ui| {
                if ui.add(egui::Button::new("Zoom in").shortcut_text("Ctrl++")).clicked() {
                    self.canvas.zoom_center(1.25);
                }
                if ui.add(egui::Button::new("Zoom out").shortcut_text("Ctrl+-")).clicked() {
                    self.canvas.zoom_center(0.8);
                }
                if ui.add(egui::Button::new("Actual size").shortcut_text("Ctrl+1")).clicked() {
                    self.canvas.zoom_center(1.0 / self.canvas.zoom);
                }
                if ui.add(egui::Button::new("Fit to window").shortcut_text("Ctrl+0")).clicked() {
                    self.zoom_fit(layout);
                }
                ui.separator();
                ui.checkbox(&mut self.show_browser, "Browser panel");
                ui.separator();
                dialogs::diagram::display_options(ui, &mut self.diagram);
            });
            ui.menu_button("Format", |ui| {
                ui.label(RichText::new("Align selected objects").weak());
                for (label, how) in [
                    ("Align left", Align::Left),
                    ("Align center", Align::HCenter),
                    ("Align right", Align::Right),
                    ("Align top", Align::Top),
                    ("Align middle", Align::VMiddle),
                    ("Align bottom", Align::Bottom),
                ] {
                    if ui.button(label).clicked() {
                        self.align(layout, how);
                    }
                }
                ui.separator();
                if ui.button("Reset route of selected references").clicked() {
                    self.reset_routes(false);
                }
                if ui.button("Reset all reference routes").clicked() {
                    self.reset_routes(true);
                }
                ui.separator();
                if ui.button("Bring to front").clicked() {
                    self.reorder(true);
                }
                if ui.button("Send to back").clicked() {
                    self.reorder(false);
                }
                ui.separator();
                ui.label(RichText::new("Color of selected tables").weak());
                ui.horizontal(|ui| {
                    if let Some(c) = crate::util::palette(ui, None) {
                        self.set_table_color(c);
                    }
                });
            });
            ui.menu_button("Database", |ui| {
                if ui.add(egui::Button::new("Generate database…").shortcut_text("Ctrl+G")).clicked() {
                    self.open_sql_dialog(false);
                }
                if ui.add(egui::Button::new("Check model").shortcut_text("F4")).clicked() {
                    self.run_check();
                }
                ui.separator();
                if ui.button("Diagram properties…").clicked() {
                    self.open_sheet(None);
                }
            });
            ui.menu_button("Help", |ui| {
                if ui.button("Shortcuts & about").clicked() {
                    self.show_about = true;
                }
            });
        });
    }

    fn toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for t in Tool::ALL {
                if tool_button(ui, t, self.tool == t).clicked() {
                    self.tool = t;
                }
                if t == Tool::Reference {
                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(4.0);
                }
            }
            ui.add_space(8.0);
            ui.separator();
            ui.add_space(8.0);
            if ui.button("−").on_hover_text("Zoom out").clicked() {
                self.canvas.zoom_center(0.8);
            }
            ui.label(format!("{:>4.0}%", self.canvas.zoom * 100.0));
            if ui.button("+").on_hover_text("Zoom in").clicked() {
                self.canvas.zoom_center(1.25);
            }
            let any_table = self.selection.iter().any(|id| self.diagram.table(*id).is_some());
            if any_table {
                ui.add_space(8.0);
                ui.separator();
                ui.label("Color:");
                let current = {
                    let mut it = self.diagram.tables.iter().filter(|t| self.selection.contains(&t.id)).map(|t| t.color);
                    let first = it.next();
                    if it.all(|c| Some(c) == first) { first } else { None }
                };
                if let Some(c) = crate::util::palette(ui, current) {
                    self.set_table_color(c);
                }
            }
        });
    }

    fn browser(&mut self, ui: &mut Ui, layout: &Layout) {
        ui.add(egui::TextEdit::singleline(&mut self.browser_filter).hint_text("🔍 Filter").desired_width(f32::INFINITY));
        ui.add_space(4.0);
        let filter = self.browser_filter.to_lowercase();
        let matches = |s: &str| filter.is_empty() || s.to_lowercase().contains(&filter);
        let mut clicked: Option<Id> = None;
        let mut open: Option<Id> = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let mut item = |ui: &mut Ui, id: Id, label: String| {
                let r = ui.selectable_label(self.selection.contains(&id), label);
                if r.clicked() {
                    clicked = Some(id);
                }
                if r.double_clicked() {
                    open = Some(id);
                }
            };
            let d = &self.diagram;
            let mut tables: Vec<_> = d.tables.iter().filter(|t| matches(&t.qualified_name())).collect();
            tables.sort_by_key(|t| t.qualified_name().to_lowercase());
            egui::CollapsingHeader::new(format!("Tables ({})", tables.len())).default_open(true).show(ui, |ui| {
                for t in tables {
                    item(ui, t.id, format!("▦ {}", t.qualified_name()));
                }
            });
            let refs: Vec<_> = d.references.iter().filter(|r| matches(&r.name)).collect();
            egui::CollapsingHeader::new(format!("References ({})", refs.len())).default_open(true).show(ui, |ui| {
                for r in refs {
                    item(ui, r.id, format!("↗ {}", r.name));
                }
            });
            let shapes: Vec<_> = d.shapes.iter().filter(|s| matches(&s.text) || matches(s.kind.label())).collect();
            egui::CollapsingHeader::new(format!("Shapes ({})", shapes.len())).default_open(false).show(ui, |ui| {
                for s in shapes {
                    let text = s.text.lines().next().unwrap_or("").chars().take(24).collect::<String>();
                    item(ui, s.id, format!("◇ {} {}", s.kind.label(), text));
                }
            });
        });
        if let Some(id) = clicked {
            self.select_and_show(id, layout);
        }
        if let Some(id) = open {
            self.open_sheet(Some(id));
        }
    }

    fn results(&mut self, ui: &mut Ui, layout: &Layout) {
        let Some(issues) = &self.issues else { return };
        let mut close = false;
        let mut recheck = false;
        let mut goto: Option<Id> = None;
        ui.horizontal(|ui| {
            ui.strong("Check model results");
            let errors = issues.iter().filter(|i| i.severity == Severity::Error).count();
            ui.label(format!("{errors} error(s), {} warning(s)", issues.len() - errors));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("✖").on_hover_text("Close").clicked() {
                    close = true;
                }
                if ui.small_button("⟳ Re-check").clicked() {
                    recheck = true;
                }
            });
        });
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if issues.is_empty() {
                ui.label(RichText::new("✔ No problems found.").color(egui::Color32::from_rgb(0x2e, 0x8b, 0x3c)));
            }
            for issue in issues {
                let (icon, color) = match issue.severity {
                    Severity::Error => ("⛔", egui::Color32::from_rgb(0xc0, 0x30, 0x30)),
                    Severity::Warning => ("⚠", egui::Color32::from_rgb(0xb0, 0x7a, 0x10)),
                };
                let r = ui.add(egui::Button::selectable(false, RichText::new(format!("{icon}  {}", issue.message)).color(color)));
                if r.clicked() {
                    goto = issue.object;
                }
                if r.double_clicked() {
                    if let Some(id) = issue.object {
                        self.sheet = Sheet::open(&self.diagram, Some(id));
                    }
                }
            }
        });
        if close {
            self.issues = None;
        } else if recheck {
            self.run_check();
        } else if let Some(id) = goto {
            self.select_and_show(id, layout);
        }
    }

    fn status_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(&self.status);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(self.dialect().name());
                ui.separator();
                ui.label(format!(
                    "{} tables · {} references · {} selected",
                    self.diagram.tables.len(),
                    self.diagram.references.len(),
                    self.selection.len()
                ));
                if self.dirty() {
                    ui.separator();
                    ui.label(RichText::new("● modified").color(egui::Color32::from_rgb(0xc0, 0x7a, 0x10)));
                }
            });
        });
    }

    /// Opens (or updates) the Generate Database dialog. The current selection
    /// is offered as a scope; `for_selection` makes it the starting choice.
    fn open_sql_dialog(&mut self, for_selection: bool) {
        let dlg = self.sql_dialog.get_or_insert_with(SqlDialog::new);
        dlg.set_selection(&self.diagram, &self.selection, for_selection);
    }

    fn recent_menu(&mut self, ui: &mut Ui) {
        ui.add_enabled_ui(!self.recent.files.is_empty(), |ui| {
            ui.menu_button("Open recent", |ui| {
                let mut open = None;
                for (i, f) in self.recent.files.iter().enumerate() {
                    let label = format!("{}  {}", i + 1, f.path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default());
                    if ui.button(label).on_hover_text(f.path.display().to_string()).clicked() {
                        open = Some(f.path.clone());
                    }
                }
                ui.separator();
                if ui.button("Clear list").clicked() {
                    self.recent.clear();
                }
                if let Some(p) = open {
                    self.request(Pending::Open(Some(p)));
                }
            });
        });
    }

    /// The welcome screen replaces the whole editor.
    fn welcome_ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let sc = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(m, k)));
        let modal_open = self.error.is_some();
        let mut action = None;
        if !modal_open && sc(Modifiers::COMMAND, Key::N) {
            action = Some(WelcomeAction::New);
        }
        if !modal_open && sc(Modifiers::COMMAND, Key::O) {
            action = Some(WelcomeAction::Open);
        }
        egui::CentralPanel::default().show(ui, |ui| {
            if let Some(a) = welcome::show(ui, &self.recent) {
                action = Some(a);
            }
        });
        match action {
            Some(WelcomeAction::New) => self.perform(Pending::New),
            Some(WelcomeAction::Open) => self.perform(Pending::Open(None)),
            Some(WelcomeAction::OpenRecent(p)) => self.perform(Pending::Open(Some(p))),
            Some(WelcomeAction::Forget(p)) => self.recent.remove(&p),
            Some(WelcomeAction::ClearRecent) => self.recent.clear(),
            None => {}
        }
    }

    fn modals(&mut self, ctx: &egui::Context) {
        if let Some(p) = self.confirm.clone() {
            let mut choice: Option<i32> = None;
            egui::Modal::new(egui::Id::unique("confirm_unsaved")).show(ctx, |ui| {
                ui.set_width(360.0);
                ui.heading("Unsaved changes");
                ui.label(format!("Save changes to “{}” before continuing?", self.file_name()));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Save").clicked() {
                        choice = Some(0);
                    }
                    if ui.button("Don't save").clicked() {
                        choice = Some(1);
                    }
                    if ui.button("Cancel").clicked() {
                        choice = Some(2);
                    }
                });
            });
            match choice {
                Some(0) => {
                    self.confirm = None;
                    if self.save(false) {
                        self.perform(p);
                    }
                }
                Some(1) => {
                    self.confirm = None;
                    self.perform(p);
                }
                Some(_) => self.confirm = None,
                None => {}
            }
        }
        if let Some(e) = self.error.clone() {
            let r = egui::Modal::new(egui::Id::unique("error")).show(ctx, |ui| {
                ui.set_width(400.0);
                ui.heading("Error");
                ui.label(e);
                ui.add_space(8.0);
                ui.button("OK").clicked()
            });
            if r.inner || r.should_close() {
                self.error = None;
            }
        }
        if self.show_about {
            egui::Window::new("About Errol")
                .open(&mut self.show_about)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("Physical data model diagrams, PowerDesigner style.");
                    ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
                    ui.separator();
                    egui::Grid::new("shortcuts").num_columns(2).spacing([16.0, 4.0]).show(ui, |ui| {
                        for (k, v) in [
                            ("T / R / Esc", "Table tool / Reference tool / Pointer"),
                            ("Right click", "Back to the pointer (while a tool is active)"),
                            ("Double click", "Properties of the object (or of the diagram)"),
                            ("Drag child → parent", "Create a reference with the Reference tool"),
                            ("Wheel / Shift+Wheel", "Scroll"),
                            ("Ctrl+Wheel", "Zoom"),
                            ("Middle drag / Space+drag", "Pan"),
                            ("Shift/Ctrl+click", "Add to / remove from the selection"),
                            ("Arrows", "Nudge the selection"),
                            ("Alt+drag a column", "Reorder the columns of a table"),
                            ("Ctrl+C / X / V / D", "Copy / cut / paste / duplicate"),
                            ("Ctrl+Z / Ctrl+Y", "Undo / redo"),
                            ("Ctrl+G", "Generate database (SQL)"),
                            ("F4", "Check model"),
                            ("Ctrl+0 / Ctrl+1", "Fit to window / actual size"),
                        ] {
                            ui.strong(k);
                            ui.label(v);
                            ui.end_row();
                        }
                    });
                });
        }
    }

    fn update_title(&mut self, ctx: &egui::Context) {
        let title = if self.welcome { APP_NAME.to_string() } else { format!(
            "{}{} — {} — {APP_NAME}",
            if self.dirty() { "● " } else { "" },
            self.diagram.name,
            self.file_name()
        ) };
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }
}

impl eframe::App for ErrolApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        // Closing the window with unsaved changes asks first.
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close && self.dirty() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm = Some(Pending::Quit);
        }
        if self.allow_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        // A diagram file dropped onto the window is opened.
        let dropped = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()));
        if let Some(path) = dropped {
            self.request(Pending::Open(Some(path)));
        }


        // Objects may have disappeared (undo, delete…).
        let d = &self.diagram;
        self.selection.retain(|id| d.kind_of(*id).is_some());

        let was_welcome = self.welcome;
        if !self.welcome {
            let layout = self.layout();
            self.shortcuts(&ctx, &layout);
        }
        // Checked after the shortcuts, so that Ctrl+W shows the welcome screen
        // in the same frame.
        if self.welcome {
            self.welcome_ui(ui);
            self.modals(&ctx);
            self.update_title(&ctx);
            // Switching screens: paint once more so the window never shows a stale frame.
            if self.welcome != was_welcome || !self.welcome {
                ctx.request_repaint();
            }
            return;
        }
        let layout = self.layout();

        egui::Panel::top("menu").show(ui, |ui| self.menu_bar(ui, &layout));
        egui::Panel::top("toolbar").show(ui, |ui| {
            ui.add_space(2.0);
            self.toolbar(ui);
            ui.add_space(2.0);
        });
        egui::Panel::bottom("status").show(ui, |ui| self.status_bar(ui));
        if self.issues.is_some() {
            egui::Panel::bottom("results").resizable(true).default_size(150.0).show(ui, |ui| self.results(ui, &layout));
        }
        if self.show_browser {
            egui::Panel::left("browser").resizable(true).default_size(220.0).show(ui, |ui| {
                ui.strong("Browser");
                ui.separator();
                self.browser(ui, &layout);
            });
        }

        let mut actions = Vec::new();
        egui::CentralPanel::no_frame().show(ui, |ui| {
            let dialect = self.dialect();
            actions = canvas::show(
                ui,
                &mut self.canvas,
                CanvasCtx {
                    diagram: &mut self.diagram,
                    layout: &layout,
                    selection: &mut self.selection,
                    tool: &mut self.tool,
                    dialect,
                },
            );
        });
        for a in actions {
            match a {
                CanvasAction::OpenProperties(target) => self.open_sheet(target),
                CanvasAction::Delete => self.delete_selection(),
                CanvasAction::Duplicate => self.duplicate(),
                CanvasAction::Copy => self.copy(&ctx),
                CanvasAction::Cut => {
                    self.copy(&ctx);
                    self.delete_selection();
                }
                CanvasAction::Paste => self.paste(None),
                CanvasAction::BringToFront => self.reorder(true),
                CanvasAction::SendToBack => self.reorder(false),
                CanvasAction::SetTableColor(c) => self.set_table_color(c),
                CanvasAction::ResetRoutes => self.reset_routes(false),
                CanvasAction::GenerateSqlForSelection => self.open_sql_dialog(true),
                CanvasAction::Status(s) => self.status = s,
            }
        }

        // Windows.
        if let Some(sheet) = &mut self.sheet {
            if !dialogs::show_sheet(&ctx, sheet, &mut self.diagram) {
                self.sheet = None;
            }
        }
        if let Some(dlg) = &mut self.sql_dialog {
            match dlg.show(&ctx, &self.diagram) {
                SqlDialogResult::Open => {}
                SqlDialogResult::Closed => self.sql_dialog = None,
                SqlDialogResult::Save(script) => self.export_sql(Some(script)),
            }
        }
        self.modals(&ctx);

        // One undo step per finished gesture / text edit.
        let busy = self.canvas.is_busy()
            || ctx.input(|i| i.pointer.any_down())
            || ctx.text_edit_focused();
        if !busy {
            self.history.commit(&self.diagram);
        }
        self.update_title(&ctx);

        // Menus and dialogs run after the canvas was painted: if they changed
        // the diagram, paint again so the screen does not show a stale frame.
        if self.welcome || self.layout_cache.as_ref().is_some_and(|(d, _)| *d != self.diagram) {
            ctx.request_repaint();
        }
    }
}
