//! The diagram canvas: view transform, mouse tools, hit testing and painting.

use std::collections::HashSet;

use egui::{pos2, vec2, Align2, Color32, CursorIcon, FontId, PointerButton, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, Vec2};
use errol_core::geom::{self, Point, Rect as DRect};
use errol_core::scene::{self, Align, Layout, Prim};
use errol_core::{ops, route, Diagram, Id, Shape as DShape, ShapeKind};

use crate::icons::Tool;
use crate::util::c32;

pub const MIN_ZOOM: f32 = 0.1;
pub const MAX_ZOOM: f32 = 4.0;
const HANDLE: f32 = 7.0;
const SELECT_COLOR: Color32 = Color32::from_rgb(0x1f, 0x7a, 0xe0);
const DEFAULT_SHAPE: (f32, f32) = (160.0, 80.0);

/// What the canvas asks the application to do.
#[derive(Debug, Clone, PartialEq)]
pub enum CanvasAction {
    /// Open the property sheet of an object (`None` = the diagram itself).
    OpenProperties(Option<Id>),
    Delete,
    Duplicate,
    Copy,
    Cut,
    Paste,
    BringToFront,
    SendToBack,
    SetTableColor(errol_core::Color),
    /// Return the selected references to automatic routing.
    ResetRoutes,
    /// Open the SQL dialog for the selected tables and references.
    GenerateSqlForSelection,
    Status(String),
}

#[derive(Debug, Clone)]
enum Interaction {
    None,
    Pan,
    Move { press: Point, anchor_id: Id, anchor_start: Point, moved: bool, narrow_to: Option<Id> },
    RubberBand { start: Point, base: HashSet<Id> },
    Resize { id: Id, handle: usize, orig: DRect },
    NewReference { child: Id },
    NewShape { kind: ShapeKind, start: Point },
    /// Alt+dragging a column row inside a table (reorders columns).
    DragColumn { table: Id, column: Id },
    /// Dragging a segment of a reference line (re-routes it by hand).
    DragSegment { id: Id, seg: usize, press: Point, route: Vec<Point>, orthogonal: bool, started: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Handle(Id, usize),
    Table(Id),
    Reference(Id),
    Shape(Id),
}

impl Hit {
    pub fn id(self) -> Id {
        match self {
            Hit::Handle(id, _) | Hit::Table(id) | Hit::Reference(id) | Hit::Shape(id) => id,
        }
    }
}

pub struct CanvasState {
    pub offset: Vec2,
    pub zoom: f32,
    interaction: Interaction,
    /// Screen rect of the canvas during the last frame.
    pub rect: Rect,
    /// Fit the diagram whenever the canvas size changes, until the user takes
    /// control of the view (set after opening a file).
    pub auto_fit: bool,
}

impl Default for CanvasState {
    fn default() -> Self {
        CanvasState {
            offset: vec2(40.0, 40.0),
            zoom: 1.0,
            interaction: Interaction::None,
            rect: Rect::NOTHING,
            auto_fit: false,
        }
    }
}

impl CanvasState {
    fn origin(&self) -> Pos2 {
        self.rect.min + self.offset
    }
    pub fn to_screen(&self, p: Point) -> Pos2 {
        self.origin() + vec2(p.x, p.y) * self.zoom
    }
    pub fn to_diagram(&self, p: Pos2) -> Point {
        let v = (p - self.origin()) / self.zoom;
        Point::new(v.x, v.y)
    }
    fn rect_to_screen(&self, r: &DRect) -> Rect {
        Rect::from_min_max(self.to_screen(r.min()), self.to_screen(r.max()))
    }

    /// Zooms keeping the diagram point under `anchor` (screen) fixed.
    pub fn zoom_at(&mut self, anchor: Pos2, new_zoom: f32) {
        self.auto_fit = false;
        let new_zoom = new_zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        let d = self.to_diagram(anchor);
        self.zoom = new_zoom;
        let now = self.to_screen(d);
        self.offset += anchor - now;
    }

    pub fn zoom_center(&mut self, factor: f32) {
        self.zoom_at(self.rect.center(), self.zoom * factor);
    }

    /// Fits `bounds` (diagram coordinates) in the visible area.
    pub fn fit(&mut self, bounds: DRect) {
        if !self.rect.is_positive() {
            return;
        }
        let b = bounds.expand(30.0);
        let z = (self.rect.width() / b.w.max(1.0)).min(self.rect.height() / b.h.max(1.0));
        self.zoom = z.clamp(MIN_ZOOM, 1.5);
        let c = b.center();
        self.offset = self.rect.size() / 2.0 - vec2(c.x, c.y) * self.zoom;
    }

    /// Scrolls so that `r` (diagram coordinates) is centered.
    pub fn center_on(&mut self, r: DRect) {
        self.auto_fit = false;
        let c = r.center();
        self.offset = self.rect.size() / 2.0 - vec2(c.x, c.y) * self.zoom;
    }

    pub fn is_busy(&self) -> bool {
        !matches!(self.interaction, Interaction::None)
    }
}

/// Everything the canvas needs to read and edit.
pub struct CanvasCtx<'a> {
    pub diagram: &'a mut Diagram,
    pub layout: &'a Layout,
    pub selection: &'a mut HashSet<Id>,
    pub tool: &'a mut Tool,
    pub dialect: &'static dyn errol_core::Dialect,
}

fn handle_points(r: &DRect) -> [Point; 8] {
    let (x0, y0, x1, y1) = (r.x, r.y, r.x + r.w, r.y + r.h);
    let (xm, ym) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    [
        Point::new(x0, y0),
        Point::new(xm, y0),
        Point::new(x1, y0),
        Point::new(x1, ym),
        Point::new(x1, y1),
        Point::new(xm, y1),
        Point::new(x0, y1),
        Point::new(x0, ym),
    ]
}

fn resize_rect(orig: DRect, handle: usize, p: Point) -> DRect {
    let (mut x0, mut y0, mut x1, mut y1) = (orig.x, orig.y, orig.x + orig.w, orig.y + orig.h);
    match handle {
        0 => (x0, y0) = (p.x, p.y),
        1 => y0 = p.y,
        2 => (x1, y0) = (p.x, p.y),
        3 => x1 = p.x,
        4 => (x1, y1) = (p.x, p.y),
        5 => y1 = p.y,
        6 => (x0, y1) = (p.x, p.y),
        _ => x0 = p.x,
    }
    const MIN: f32 = 10.0;
    if x1 - x0 < MIN {
        if matches!(handle, 0 | 6 | 7) { x0 = x1 - MIN } else { x1 = x0 + MIN }
    }
    if y1 - y0 < MIN {
        if matches!(handle, 0..=2) { y0 = y1 - MIN } else { y1 = y0 + MIN }
    }
    DRect::new(x0, y0, x1 - x0, y1 - y0)
}

fn handle_cursor(handle: usize) -> CursorIcon {
    match handle {
        0 | 4 => CursorIcon::ResizeNwSe,
        2 | 6 => CursorIcon::ResizeNeSw,
        1 | 5 => CursorIcon::ResizeVertical,
        _ => CursorIcon::ResizeHorizontal,
    }
}

/// Topmost object under `p` (diagram coordinates).
pub fn hit_test(state: &CanvasState, d: &Diagram, layout: &Layout, selection: &HashSet<Id>, p: Point) -> Option<Hit> {
    let tol = 6.0 / state.zoom;
    // Resize handles of selected shapes.
    if selection.len() == 1 {
        for s in d.shapes.iter().filter(|s| selection.contains(&s.id)) {
            for (i, h) in handle_points(&s.rect).iter().enumerate() {
                if (h.x - p.x).abs() <= tol && (h.y - p.y).abs() <= tol {
                    return Some(Hit::Handle(s.id, i));
                }
            }
        }
    }
    for t in d.tables.iter().rev() {
        if layout.table_rect(t.id).is_some_and(|r| r.contains(p)) {
            return Some(Hit::Table(t.id));
        }
    }
    for r in d.references.iter().rev() {
        if let Some(rl) = layout.references.get(&r.id) {
            if geom::dist_to_polyline(p, &rl.points) <= tol {
                return Some(Hit::Reference(r.id));
            }
        }
    }
    for s in d.shapes.iter().rev() {
        let hit = match s.kind {
            ShapeKind::Ellipse => {
                let c = s.rect.center();
                let (rx, ry) = (s.rect.w / 2.0 + tol, s.rect.h / 2.0 + tol);
                let (dx, dy) = ((p.x - c.x) / rx, (p.y - c.y) / ry);
                dx * dx + dy * dy <= 1.0
            }
            _ => s.rect.expand(tol).contains(p),
        };
        if hit {
            return Some(Hit::Shape(s.id));
        }
    }
    None
}

/// Shows the canvas and handles its input. Returns actions for the app.
pub fn show(ui: &mut Ui, state: &mut CanvasState, mut cx: CanvasCtx<'_>) -> Vec<CanvasAction> {
    let mut actions = Vec::new();
    let (resp, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
    let prev_rect = std::mem::replace(&mut state.rect, resp.rect);
    if state.auto_fit && prev_rect != state.rect {
        if let Some(b) = cx.layout.bounds(cx.diagram) {
            state.fit(b);
        }
    }

    let (pointer, primary_pressed, primary_down, primary_released, modifiers, space) = ui.input(|i| {
        (
            i.pointer.interact_pos().or(i.pointer.hover_pos()),
            i.pointer.primary_pressed(),
            i.pointer.primary_down(),
            i.pointer.primary_released(),
            i.modifiers,
            i.key_down(egui::Key::Space),
        )
    });
    let hovered = resp.hovered();

    // --- Zoom and scroll --------------------------------------------------
    if hovered {
        let (scroll, zoom) = ui.input(|i| (i.smooth_scroll_delta(), i.zoom_delta()));
        if zoom != 1.0 {
            if let Some(p) = pointer {
                state.zoom_at(p, state.zoom * zoom);
            }
        } else if scroll != Vec2::ZERO {
            state.offset += scroll;
            state.auto_fit = false;
        }
    }
    if resp.dragged_by(PointerButton::Middle) {
        state.offset += resp.drag_delta();
        state.auto_fit = false;
    }
    if primary_pressed && hovered {
        state.auto_fit = false;
    }

    let snap = |p: Point, d: &Diagram| if d.display.snap_to_grid { p.snap(d.display.grid_size) } else { p };
    let pointer_d = pointer.map(|p| state.to_diagram(p));

    // --- Primary button press --------------------------------------------
    if primary_pressed && hovered && matches!(state.interaction, Interaction::None) {
        if let Some(p) = pointer_d {
            if space {
                state.interaction = Interaction::Pan;
            } else {
                let hit = hit_test(state, cx.diagram, cx.layout, cx.selection, p);
                match *cx.tool {
                    Tool::Pointer => pointer_press(state, &mut cx, hit, p, modifiers),
                    Tool::Table => {
                        let name = cx.diagram.unique_table_name("table");
                        let t = errol_core::Table::new(name.clone(), snap(p, cx.diagram));
                        cx.selection.clear();
                        cx.selection.insert(t.id);
                        cx.diagram.tables.push(t);
                        actions.push(CanvasAction::Status(format!(
                            "Created table {name}. Double-click it to edit; right-click or Esc to stop creating tables."
                        )));
                    }
                    Tool::Reference => match hit {
                        Some(Hit::Table(id)) => state.interaction = Interaction::NewReference { child: id },
                        _ => actions.push(CanvasAction::Status(
                            "Press on the child table and release on the parent table.".into(),
                        )),
                    },
                    Tool::Shape(kind) => {
                        state.interaction = Interaction::NewShape { kind, start: snap(p, cx.diagram) };
                    }
                }
            }
        }
    }

    // --- Dragging ---------------------------------------------------------
    if let (Some(p), true) = (pointer_d, primary_down) {
        match &mut state.interaction {
            Interaction::Pan => state.offset += ui.input(|i| i.pointer.delta()),
            Interaction::Move { press, anchor_id, anchor_start, moved, .. } => {
                let raw = anchor_start.add(p.sub(*press));
                let target = snap(raw, cx.diagram);
                let current = cx
                    .diagram
                    .table(*anchor_id)
                    .map(|t| t.position)
                    .or_else(|| cx.diagram.shape(*anchor_id).map(|s| s.rect.min()));
                if let Some(cur) = current {
                    let delta = target.sub(cur);
                    if p.dist(*press) * state.zoom > 2.0 || *moved {
                        if delta.x != 0.0 || delta.y != 0.0 {
                            let movable: HashSet<Id> = cx.selection.clone();
                            ops::move_objects(cx.diagram, &movable, delta);
                        }
                        *moved = true;
                    }
                }
            }
            Interaction::DragSegment { id, seg, press, route, orthogonal, started } => {
                let delta = p.sub(*press);
                if *started || delta.len() * state.zoom > 3.0 {
                    *started = true;
                    let grid = cx.diagram.display.grid_size;
                    let snapping = cx.diagram.display.snap_to_grid;
                    let snap1 = |v: f32| if snapping && grid > 0.0 { (v / grid).round() * grid } else { v };
                    let waypoints = if *orthogonal {
                        route::drag_segment(route, *seg, delta, snap1)
                    } else {
                        route::drag_free(route, *seg, *press, snap(p, cx.diagram), 8.0 / state.zoom)
                    };
                    if let Some(r) = cx.diagram.reference_mut(*id) {
                        r.waypoints = waypoints;
                    }
                }
            }
            Interaction::DragColumn { table, column } => {
                // Live reorder: the column goes after every other row above the pointer.
                if let Some(tl) = cx.layout.tables.get(table) {
                    let to = tl.rows.iter().filter(|r| r.column != *column && r.y < p.y).count();
                    if let Some(t) = cx.diagram.table_mut(*table) {
                        if let Some(from) = t.columns.iter().position(|c| c.id == *column) {
                            if from != to {
                                let c = t.columns.remove(from);
                                t.columns.insert(to.min(t.columns.len()), c);
                            }
                        }
                    }
                }
            }
            Interaction::Resize { id, handle, orig } => {
                let r = resize_rect(*orig, *handle, snap(p, cx.diagram));
                if let Some(s) = cx.diagram.shape_mut(*id) {
                    s.rect = r;
                }
            }
            _ => {}
        }
    }

    // --- Release ----------------------------------------------------------
    if primary_released || (!primary_down && !matches!(state.interaction, Interaction::None)) {
        let interaction = std::mem::replace(&mut state.interaction, Interaction::None);
        let p = pointer_d.unwrap_or_default();
        match interaction {
            Interaction::Move { moved: false, narrow_to: Some(id), .. } => {
                cx.selection.clear();
                cx.selection.insert(id);
            }
            Interaction::RubberBand { start, base } => {
                let band = DRect::from_points(start, p);
                let mut sel = base;
                for t in &cx.diagram.tables {
                    if cx.layout.table_rect(t.id).is_some_and(|r| band.contains_rect(&r)) {
                        sel.insert(t.id);
                    }
                }
                for s in &cx.diagram.shapes {
                    if band.contains_rect(&s.rect) {
                        sel.insert(s.id);
                    }
                }
                for r in &cx.diagram.references {
                    if cx.layout.references.get(&r.id).is_some_and(|rl| rl.points.iter().all(|q| band.contains(*q))) {
                        sel.insert(r.id);
                    }
                }
                *cx.selection = sel;
            }
            Interaction::NewReference { child } => {
                match hit_test(state, cx.diagram, cx.layout, cx.selection, p) {
                    Some(Hit::Table(parent)) => {
                        let has_key = cx
                            .diagram
                            .table(parent)
                            .is_some_and(|t| t.primary_key.is_some() || !t.unique_keys.is_empty());
                        if let Some(id) = ops::create_reference(cx.diagram, child, parent, cx.dialect) {
                            cx.selection.clear();
                            cx.selection.insert(id);
                            let r = cx.diagram.reference(id).unwrap();
                            actions.push(CanvasAction::Status(if has_key {
                                format!("Created reference {} ({} join column(s) migrated).", r.name, r.joins.len())
                            } else {
                                format!(
                                    "Created reference {}. The parent table has no primary key: define its joins in the reference properties.",
                                    r.name
                                )
                            }));
                        }
                    }
                    _ => actions.push(CanvasAction::Status("Reference cancelled: release over the parent table.".into())),
                }
            }
            Interaction::NewShape { kind, start } => {
                let end = snap(p, cx.diagram);
                let mut r = DRect::from_points(start, end);
                if r.w < 6.0 || r.h < 6.0 {
                    let (w, h) = if kind == ShapeKind::Text { (120.0, 30.0) } else { DEFAULT_SHAPE };
                    r = DRect::new(start.x, start.y, w, h);
                }
                let s = DShape::new(kind, r);
                cx.selection.clear();
                cx.selection.insert(s.id);
                cx.diagram.shapes.push(s);
            }
            _ => {}
        }
    }

    // --- Double click and context menu -----------------------------------
    if resp.double_clicked() && *cx.tool == Tool::Pointer {
        if let Some(p) = pointer_d {
            let hit = hit_test(state, cx.diagram, cx.layout, cx.selection, p);
            actions.push(CanvasAction::OpenProperties(hit.map(Hit::id)));
        }
    }

    let mut show_menu = true;
    if resp.secondary_clicked() {
        if *cx.tool != Tool::Pointer {
            // PowerDesigner: right click drops the current tool.
            *cx.tool = Tool::Pointer;
            show_menu = false;
        } else if let Some(p) = pointer_d {
            match hit_test(state, cx.diagram, cx.layout, cx.selection, p) {
                Some(h) if !cx.selection.contains(&h.id()) => {
                    cx.selection.clear();
                    cx.selection.insert(h.id());
                }
                None => cx.selection.clear(),
                _ => {}
            }
        }
    }
    if show_menu {
        let sel_len = cx.selection.len();
        let any_table = cx.selection.iter().any(|id| cx.diagram.table(*id).is_some());
        let any_shape = cx.selection.iter().any(|id| cx.diagram.shape(*id).is_some());
        let any_reference = cx.selection.iter().any(|id| cx.diagram.reference(*id).is_some());
        let single = (sel_len == 1).then(|| *cx.selection.iter().next().unwrap());
        resp.context_menu(|ui| {
            if let Some(id) = single {
                if ui.button("Properties…").clicked() {
                    actions.push(CanvasAction::OpenProperties(Some(id)));
                    ui.close();
                }
                ui.separator();
            }
            if sel_len > 0 {
                if ui.button("Cut").clicked() {
                    actions.push(CanvasAction::Cut);
                    ui.close();
                }
                if ui.button("Copy").clicked() {
                    actions.push(CanvasAction::Copy);
                    ui.close();
                }
            }
            if ui.button("Paste").clicked() {
                actions.push(CanvasAction::Paste);
                ui.close();
            }
            if sel_len > 0 {
                if ui.button("Duplicate").clicked() {
                    actions.push(CanvasAction::Duplicate);
                    ui.close();
                }
                if ui.button("Delete").clicked() {
                    actions.push(CanvasAction::Delete);
                    ui.close();
                }
            }
            if any_table || any_reference {
                ui.separator();
                if ui.button("Generate SQL…").on_hover_text("SQL script for the selected tables and references only").clicked() {
                    actions.push(CanvasAction::GenerateSqlForSelection);
                    ui.close();
                }
            }
            if any_reference {
                ui.separator();
                if ui.button("Reset route (automatic)").on_hover_text("Forget the manual route and let the line avoid tables automatically").clicked() {
                    actions.push(CanvasAction::ResetRoutes);
                    ui.close();
                }
            }
            if any_shape {
                ui.separator();
                if ui.button("Bring to front").clicked() {
                    actions.push(CanvasAction::BringToFront);
                    ui.close();
                }
                if ui.button("Send to back").clicked() {
                    actions.push(CanvasAction::SendToBack);
                    ui.close();
                }
            }
            if any_table {
                ui.separator();
                ui.label("Table color");
                ui.horizontal(|ui| {
                    if let Some(c) = crate::util::palette(ui, None) {
                        actions.push(CanvasAction::SetTableColor(c));
                        ui.close();
                    }
                });
            }
            if sel_len == 0 {
                ui.separator();
                if ui.button("Diagram properties…").clicked() {
                    actions.push(CanvasAction::OpenProperties(None));
                    ui.close();
                }
            }
        });
    }

    // --- Cursor -----------------------------------------------------------
    if hovered {
        let cursor = match (&state.interaction, *cx.tool) {
            (Interaction::Pan, _) => CursorIcon::Grabbing,
            (Interaction::Move { .. }, _) => CursorIcon::Move,
            (Interaction::Resize { handle, .. }, _) => handle_cursor(*handle),
            (Interaction::DragColumn { .. }, _) => CursorIcon::Grabbing,
            (Interaction::None, Tool::Pointer)
                if modifiers.alt
                    && pointer_d.is_some_and(|p| cx.layout.tables.values().any(|t| t.row_at(p).is_some())) =>
            {
                CursorIcon::Grab
            }
            (Interaction::DragSegment { route, seg, orthogonal, .. }, _) => segment_cursor(route, *seg, *orthogonal),
            (_, Tool::Table) | (_, Tool::Shape(_)) => CursorIcon::Crosshair,
            (_, Tool::Reference) => CursorIcon::Alias,
            _ if space => CursorIcon::Grab,
            _ => match pointer_d.and_then(|p| hit_test(state, cx.diagram, cx.layout, cx.selection, p)) {
                Some(Hit::Handle(_, h)) => handle_cursor(h),
                Some(Hit::Table(_)) | Some(Hit::Shape(_)) => CursorIcon::Move,
                Some(Hit::Reference(id)) => match (cx.layout.references.get(&id), pointer_d) {
                    (Some(rl), Some(p)) => {
                        segment_cursor(&rl.points, route::nearest_segment(&rl.points, p), cx.diagram.display.orthogonal_references)
                    }
                    _ => CursorIcon::PointingHand,
                },
                None => CursorIcon::Default,
            },
        };
        ui.ctx().set_cursor_icon(cursor);
    }

    // --- Paint ------------------------------------------------------------
    paint(&painter, state, cx.diagram, cx.layout, cx.selection, *cx.tool, pointer_d);
    actions
}

fn segment_cursor(route: &[Point], seg: usize, orthogonal: bool) -> CursorIcon {
    if !orthogonal || route.len() < 2 {
        CursorIcon::Move
    } else if route::segment_is_horizontal(route, seg) {
        CursorIcon::ResizeVertical
    } else {
        CursorIcon::ResizeHorizontal
    }
}

fn pointer_press(state: &mut CanvasState, cx: &mut CanvasCtx<'_>, hit: Option<Hit>, p: Point, m: egui::Modifiers) {
    let toggle = m.shift || m.command;
    if m.alt {
        if let Some(Hit::Table(table)) = hit {
            if let Some(column) = cx.layout.tables.get(&table).and_then(|l| l.row_at(p)) {
                cx.selection.clear();
                cx.selection.insert(table);
                state.interaction = Interaction::DragColumn { table, column };
                return;
            }
        }
    }
    match hit {
        Some(Hit::Handle(id, handle)) => {
            if let Some(s) = cx.diagram.shape(id) {
                state.interaction = Interaction::Resize { id, handle, orig: s.rect };
            }
        }
        Some(Hit::Reference(id)) if !toggle => {
            cx.selection.clear();
            cx.selection.insert(id);
            if let Some(rl) = cx.layout.references.get(&id) {
                state.interaction = Interaction::DragSegment {
                    id,
                    seg: route::nearest_segment(&rl.points, p),
                    press: p,
                    route: rl.points.clone(),
                    orthogonal: cx.diagram.display.orthogonal_references,
                    started: false,
                };
            }
        }
        Some(h) => {
            let id = h.id();
            let mut narrow_to = None;
            if toggle {
                if !cx.selection.remove(&id) {
                    cx.selection.insert(id);
                }
            } else if !cx.selection.contains(&id) {
                cx.selection.clear();
                cx.selection.insert(id);
            } else {
                narrow_to = Some(id);
            }
            let anchor = match h {
                Hit::Table(id) => cx.diagram.table(id).map(|t| t.position),
                Hit::Shape(id) => cx.diagram.shape(id).map(|s| s.rect.min()),
                _ => None,
            };
            if let (Some(anchor_start), true) = (anchor, cx.selection.contains(&id)) {
                state.interaction = Interaction::Move { press: p, anchor_id: id, anchor_start, moved: false, narrow_to };
            }
        }
        None => {
            let base = if toggle { cx.selection.clone() } else { HashSet::new() };
            if !toggle {
                cx.selection.clear();
            }
            state.interaction = Interaction::RubberBand { start: p, base };
        }
    }
}

// ---------------------------------------------------------------------------
// Painting
// ---------------------------------------------------------------------------

fn paint(
    painter: &egui::Painter,
    state: &CanvasState,
    d: &Diagram,
    layout: &Layout,
    selection: &HashSet<Id>,
    tool: Tool,
    pointer: Option<Point>,
) {
    let rect = state.rect;
    painter.rect_filled(rect, 0.0, Color32::WHITE);
    if d.display.show_grid {
        paint_grid(painter, state, d.display.grid_size);
    }

    let prims = scene::build(d, layout);
    let visible = {
        let a = state.to_diagram(rect.min);
        let b = state.to_diagram(rect.max);
        DRect::from_points(a, b).expand(50.0)
    };
    for prim in &prims {
        paint_prim(painter, state, prim, &visible);
    }

    // Selection overlay.
    let sel_stroke = Stroke::new(2.0, SELECT_COLOR);
    for id in selection {
        if let Some(r) = layout.table_rect(*id) {
            painter.rect_stroke(state.rect_to_screen(&r).expand(2.0), 2.0, sel_stroke, StrokeKind::Outside);
        } else if let Some(rl) = layout.references.get(id) {
            let pts: Vec<Pos2> = rl.points.iter().map(|p| state.to_screen(*p)).collect();
            painter.add(Shape::line(pts.clone(), Stroke::new(3.0, SELECT_COLOR.gamma_multiply(0.6))));
            for p in [pts[0], *pts.last().unwrap()] {
                painter.circle_filled(p, 3.5, SELECT_COLOR);
            }
            // Drag handles at the middle of each segment.
            for w in pts.windows(2) {
                if w[0].distance(w[1]) > 2.0 * HANDLE {
                    let hr = Rect::from_center_size(w[0].lerp(w[1], 0.5), vec2(HANDLE, HANDLE));
                    painter.rect(hr, 1.0, Color32::WHITE, Stroke::new(1.0, SELECT_COLOR), StrokeKind::Middle);
                }
            }
        } else if let Some(s) = d.shape(*id) {
            let r = state.rect_to_screen(&s.rect);
            painter.rect_stroke(r, 0.0, Stroke::new(1.0, SELECT_COLOR), StrokeKind::Outside);
            if selection.len() == 1 {
                for h in handle_points(&s.rect) {
                    let c = state.to_screen(h);
                    let hr = Rect::from_center_size(c, vec2(HANDLE, HANDLE));
                    painter.rect(hr, 1.0, Color32::WHITE, Stroke::new(1.0, SELECT_COLOR), StrokeKind::Middle);
                }
            }
        }
    }

    // Gesture previews.
    if let Interaction::DragColumn { table, column } = &state.interaction {
        if let Some(tl) = layout.tables.get(table) {
            if let Some(row) = tl.rows.iter().find(|r| r.column == *column) {
                let r = DRect::new(tl.rect.x, row.y - scene::ROW_H / 2.0, tl.rect.w, scene::ROW_H);
                painter.rect(
                    state.rect_to_screen(&r),
                    0.0,
                    SELECT_COLOR.gamma_multiply(0.15),
                    Stroke::new(1.0, SELECT_COLOR),
                    StrokeKind::Inside,
                );
            }
        }
    }
    match (&state.interaction, pointer) {
        (Interaction::RubberBand { start, .. }, Some(p)) => {
            let r = Rect::from_two_pos(state.to_screen(*start), state.to_screen(p));
            painter.rect(
                r,
                0.0,
                SELECT_COLOR.gamma_multiply(0.08),
                Stroke::new(1.0, SELECT_COLOR),
                StrokeKind::Middle,
            );
        }
        (Interaction::NewReference { child }, Some(p)) => {
            if let Some(cr) = layout.table_rect(*child) {
                let target = match hit_test(state, d, layout, selection, p) {
                    Some(Hit::Table(id)) => {
                        let tr = layout.table_rect(id).unwrap();
                        painter.rect_stroke(
                            state.rect_to_screen(&tr).expand(3.0),
                            2.0,
                            Stroke::new(2.0, Color32::from_rgb(0x2e, 0xa0, 0x43)),
                            StrokeKind::Outside,
                        );
                        tr.center()
                    }
                    _ => p,
                };
                let a = state.to_screen(cr.boundary_towards(target));
                let b = state.to_screen(target);
                painter.add(Shape::dashed_line(&[a, b], Stroke::new(1.5, SELECT_COLOR), 6.0, 4.0));
            }
        }
        (Interaction::NewShape { start, .. }, Some(p)) => {
            let r = Rect::from_two_pos(state.to_screen(*start), state.to_screen(p));
            painter.rect_stroke(r, 0.0, Stroke::new(1.0, SELECT_COLOR), StrokeKind::Middle);
        }
        _ => {}
    }

    // Hover highlight while using the reference tool.
    if tool == Tool::Reference && matches!(state.interaction, Interaction::None) {
        if let Some(Hit::Table(id)) = pointer.and_then(|p| hit_test(state, d, layout, selection, p)) {
            let r = layout.table_rect(id).unwrap();
            painter.rect_stroke(
                state.rect_to_screen(&r).expand(2.0),
                2.0,
                Stroke::new(1.5, SELECT_COLOR.gamma_multiply(0.7)),
                StrokeKind::Outside,
            );
        }
    }
}

fn paint_grid(painter: &egui::Painter, state: &CanvasState, grid: f32) {
    let mut step = grid.max(1.0);
    while step * state.zoom < 8.0 {
        step *= 5.0;
    }
    let major = step * 5.0;
    let rect = state.rect;
    let a = state.to_diagram(rect.min);
    let b = state.to_diagram(rect.max);
    let minor_c = Color32::from_gray(242);
    let major_c = Color32::from_gray(228);
    let mut x = (a.x / step).floor() * step;
    while x <= b.x {
        let sx = state.to_screen(Point::new(x, 0.0)).x;
        let is_major = (x / major).round() * major == x;
        painter.line_segment(
            [pos2(sx, rect.top()), pos2(sx, rect.bottom())],
            Stroke::new(1.0, if is_major { major_c } else { minor_c }),
        );
        x += step;
    }
    let mut y = (a.y / step).floor() * step;
    while y <= b.y {
        let sy = state.to_screen(Point::new(0.0, y)).y;
        let is_major = (y / major).round() * major == y;
        painter.line_segment(
            [pos2(rect.left(), sy), pos2(rect.right(), sy)],
            Stroke::new(1.0, if is_major { major_c } else { minor_c }),
        );
        y += step;
    }
}

fn stroke_of(s: Option<(errol_core::Color, f32)>, zoom: f32) -> Stroke {
    s.map(|(c, w)| Stroke::new((w * zoom).max(0.5), c32(c))).unwrap_or(Stroke::NONE)
}

fn paint_prim(painter: &egui::Painter, state: &CanvasState, prim: &Prim, visible: &DRect) {
    let z = state.zoom;
    match prim {
        Prim::Rect { rect, fill, stroke, radius } => {
            if !rect.intersects(visible) {
                return;
            }
            painter.rect(state.rect_to_screen(rect), radius * z, c32(*fill), stroke_of(*stroke, z), StrokeKind::Middle);
        }
        Prim::Ellipse { rect, fill, stroke } => {
            if !rect.intersects(visible) {
                return;
            }
            let r = state.rect_to_screen(rect);
            painter.add(Shape::ellipse_filled(r.center(), r.size() / 2.0, c32(*fill)));
            let st = stroke_of(*stroke, z);
            if st != Stroke::NONE {
                painter.add(Shape::ellipse_stroke(r.center(), r.size() / 2.0, st));
            }
        }
        Prim::Polyline { points, color, width, dashed } => {
            let pts: Vec<Pos2> = points.iter().map(|p| state.to_screen(*p)).collect();
            let st = Stroke::new((width * z).max(0.6), c32(*color));
            if *dashed {
                painter.add(Shape::dashed_line(&pts, st, 6.0 * z, 4.0 * z));
            } else {
                painter.add(Shape::line(pts, st));
            }
        }
        Prim::Polygon { points, fill, stroke } => {
            let pts: Vec<Pos2> = points.iter().map(|p| state.to_screen(*p)).collect();
            painter.add(Shape::convex_polygon(pts, c32(*fill), stroke_of(*stroke, z)));
        }
        Prim::Text { pos: p, text, size, color, align, underline } => {
            let px = size * z;
            if px < 3.5 || !visible.contains(*p) {
                return;
            }
            let anchor = match align {
                Align::Left => Align2::LEFT_CENTER,
                Align::Center => Align2::CENTER_CENTER,
                Align::Right => Align2::RIGHT_CENTER,
            };
            let r = painter.text(state.to_screen(*p), anchor, text, FontId::monospace(px), c32(*color));
            if *underline {
                let y = r.bottom() - 0.12 * px;
                painter.line_segment([pos2(r.left(), y), pos2(r.right(), y)], Stroke::new((0.8 * z).max(0.5), c32(*color)));
            }
        }
    }
}
