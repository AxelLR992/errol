//! Layout of diagram symbols and a GUI-independent display list.
//!
//! The canvas (egui) and the SVG/PNG exporters both draw the primitives produced
//! here, so exported images look exactly like the editor.

use std::collections::{HashMap, HashSet};

use crate::geom::{Point, Rect};
use crate::model::*;

/// All text is drawn with a monospace font (Hack); its advance is 0.602 em.
pub const CHAR_WIDTH_EM: f32 = 0.602;
pub const FONT_SIZE: f32 = 12.0;
pub const SMALL_FONT_SIZE: f32 = 10.0;
pub const HEADER_H: f32 = 24.0;
pub const ROW_H: f32 = 17.0;
pub const PAD_X: f32 = 8.0;
pub const COL_GAP: f32 = 14.0;
pub const BOTTOM_PAD: f32 = 6.0;
pub const MIN_TABLE_W: f32 = 110.0;
pub const EMPTY_BODY_H: f32 = 16.0;
pub const LINE_COLOR: Color = Color::rgb(0x55, 0x5b, 0x66);

pub fn text_width(s: &str, size: f32) -> f32 {
    s.chars().count() as f32 * size * CHAR_WIDTH_EM
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// A drawing primitive in diagram coordinates.
#[derive(Debug, Clone, PartialEq)]
pub enum Prim {
    Rect { rect: Rect, fill: Color, stroke: Option<(Color, f32)>, radius: f32 },
    Ellipse { rect: Rect, fill: Color, stroke: Option<(Color, f32)> },
    Polyline { points: Vec<Point>, color: Color, width: f32, dashed: bool },
    Polygon { points: Vec<Point>, fill: Color, stroke: Option<(Color, f32)> },
    /// Text anchored at `pos`: x according to `align`, y = vertical center of the line.
    Text { pos: Point, text: String, size: f32, color: Color, align: Align, underline: bool },
}

#[derive(Debug, Clone, PartialEq)]
pub struct RowLayout {
    pub column: Id,
    /// Vertical center of the row.
    pub y: f32,
    pub name: String,
    pub data_type: String,
    pub flags: String,
    pub null_text: String,
    pub is_pk: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TableLayout {
    pub id: Id,
    pub rect: Rect,
    pub header: String,
    pub rows: Vec<RowLayout>,
    pub x_name: f32,
    pub x_type: f32,
    pub x_flags: f32,
    pub x_null: f32,
}

impl TableLayout {
    pub fn header_rect(&self) -> Rect {
        Rect::new(self.rect.x, self.rect.y, self.rect.w, HEADER_H)
    }
    /// Column whose row contains `p`, if any.
    pub fn row_at(&self, p: Point) -> Option<Id> {
        if !self.rect.contains(p) {
            return None;
        }
        self.rows.iter().find(|r| (p.y - r.y).abs() <= ROW_H / 2.0).map(|r| r.column)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReferenceLayout {
    pub id: Id,
    pub points: Vec<Point>,
}

#[derive(Debug, Clone, Default)]
pub struct Layout {
    pub tables: HashMap<Id, TableLayout>,
    pub references: HashMap<Id, ReferenceLayout>,
}

impl Layout {
    pub fn table_rect(&self, id: Id) -> Option<Rect> {
        self.tables.get(&id).map(|t| t.rect)
    }

    /// Bounding box of everything in the diagram.
    pub fn bounds(&self, d: &Diagram) -> Option<Rect> {
        let mut it = self
            .tables
            .values()
            .map(|t| t.rect)
            .chain(d.shapes.iter().map(|s| s.rect))
            .chain(self.references.values().flat_map(|r| r.points.iter().map(|p| Rect::new(p.x, p.y, 0.0, 0.0))));
        let first = it.next()?;
        Some(it.fold(first, |a, b| a.union(&b)))
    }
}

/// Key flags shown next to a column: `<pk>`, `<fk>`, `<ak>` like PowerDesigner.
fn flags(t: &Table, col: Id, fks: Option<&HashSet<Id>>) -> String {
    let mut f = Vec::new();
    if t.is_pk_column(col) {
        f.push("pk");
    }
    if fks.is_some_and(|s| s.contains(&col)) {
        f.push("fk");
    }
    if t.is_unique_column(col) {
        f.push("ak");
    }
    if f.is_empty() {
        String::new()
    } else {
        format!("<{}>", f.join(","))
    }
}

pub fn layout_table(d: &Diagram, t: &Table, fks: Option<&HashSet<Id>>) -> TableLayout {
    let opts = &d.display;
    let header = if opts.show_schema { t.qualified_name() } else { t.name.clone() };
    let header = if header.trim().is_empty() { "(unnamed)".to_string() } else { header };
    type RowText = (Id, String, String, String, String, bool);
    let rows_text: Vec<RowText> = t
        .columns
        .iter()
        .map(|c| {
            (
                c.id,
                c.name.clone(),
                if opts.show_data_types { c.data_type.to_string() } else { String::new() },
                if opts.show_key_flags { flags(t, c.id, fks) } else { String::new() },
                if opts.show_not_null {
                    if c.mandatory || t.is_pk_column(c.id) { "not null".into() } else { "null".into() }
                } else {
                    String::new()
                },
                t.is_pk_column(c.id),
            )
        })
        .collect();

    let w = |s: &String| text_width(s, FONT_SIZE);
    let max = |f: &dyn Fn(&RowText) -> f32| rows_text.iter().map(f).fold(0.0, f32::max);
    let name_w = max(&|r| w(&r.1));
    let type_w = max(&|r| w(&r.2));
    let flags_w = max(&|r| w(&r.3));
    let null_w = max(&|r| w(&r.4));

    let gap = |x: f32| if x > 0.0 { x + COL_GAP } else { 0.0 };
    let content_w = name_w + gap(type_w) + gap(flags_w) + gap(null_w);
    let width = (PAD_X * 2.0 + content_w).max(PAD_X * 2.0 + w(&header)).max(MIN_TABLE_W).ceil();
    let body_h = if rows_text.is_empty() { EMPTY_BODY_H } else { rows_text.len() as f32 * ROW_H + BOTTOM_PAD };
    let rect = Rect::new(t.position.x, t.position.y, width, HEADER_H + body_h);

    let x_name = rect.x + PAD_X;
    let x_type = x_name + name_w + if name_w > 0.0 { COL_GAP } else { 0.0 };
    let x_flags = x_type + gap(type_w);
    let x_null = x_flags + gap(flags_w);

    let rows = rows_text
        .into_iter()
        .enumerate()
        .map(|(i, (column, name, data_type, flags, null_text, is_pk))| RowLayout {
            column,
            y: rect.y + HEADER_H + BOTTOM_PAD / 2.0 + ROW_H * (i as f32 + 0.5),
            name,
            data_type,
            flags,
            null_text,
            is_pk,
        })
        .collect();

    TableLayout { id: t.id, rect, header, rows, x_name, x_type, x_flags, x_null }
}

/// Liang–Barsky: parameter interval [t0, t1] of segment p0→p1 inside `r`.
fn clip_interval(r: &Rect, p0: Point, p1: Point) -> Option<(f32, f32)> {
    let d = p1.sub(p0);
    let mut t0 = 0.0f32;
    let mut t1 = 1.0f32;
    for (p, q) in [
        (-d.x, p0.x - r.x),
        (d.x, r.x + r.w - p0.x),
        (-d.y, p0.y - r.y),
        (d.y, r.y + r.h - p0.y),
    ] {
        if p.abs() < 1e-9 {
            if q < 0.0 {
                return None;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
        }
    }
    (t0 <= t1).then_some((t0, t1))
}

fn lerp(a: Point, b: Point, t: f32) -> Point {
    a.add(b.sub(a).scale(t))
}

/// Route of a reference line from the child table to the parent table.
/// `slot` spreads parallel references between the same pair of tables.
/// Route of a reference line from the child table to the parent table.
/// `slot` spreads parallel references between the same pair of tables, and
/// `obstacles` are the other tables, which orthogonal routes avoid.
pub fn route_reference(
    r: &Reference,
    child: &Rect,
    parent: &Rect,
    slot: f32,
    orthogonal: bool,
    obstacles: &[Rect],
) -> Vec<Point> {
    if !r.waypoints.is_empty() {
        // User-routed line.
        if orthogonal {
            return crate::route::route_manual(child, parent, &r.waypoints);
        }
        let first = r.waypoints[0];
        let last = *r.waypoints.last().unwrap();
        let mut pts = vec![child.boundary_towards(first)];
        pts.extend(r.waypoints.iter().copied());
        pts.push(parent.boundary_towards(last));
        return pts;
    }
    if r.parent == r.child {
        // Self reference: a loop over the top-right corner.
        let o = slot * 12.0;
        let x_out = child.x + child.w + 28.0 + o;
        let y_top = child.y - 24.0 - o;
        let y_start = child.y + (HEADER_H + 10.0 + o).min(child.h - 4.0);
        let x_end = child.x + child.w * 0.7 - o;
        return vec![
            Point::new(child.x + child.w, y_start),
            Point::new(x_out, y_start),
            Point::new(x_out, y_top),
            Point::new(x_end, y_top),
            Point::new(x_end, child.y),
        ];
    }
    if orthogonal {
        return crate::route::route_around(child, parent, obstacles, slot)
            .unwrap_or_else(|| route_orthogonal(child, parent, slot * 12.0));
    }
    let c0 = child.center();
    let c1 = parent.center();
    let dir = c1.sub(c0).normalized();
    let off = dir.perp().scale(slot * 14.0);
    let (a, b) = (c0.add(off), c1.add(off));
    let start = clip_interval(child, a, b).map(|(_, t1)| lerp(a, b, t1)).unwrap_or(a);
    let end = clip_interval(parent, a, b).map(|(t0, _)| lerp(a, b, t0)).unwrap_or(b);
    vec![start, end]
}

/// Orthogonal route between two rectangles: a straight line when they face
/// each other, otherwise a Z-shaped route with one bend in the middle.
fn route_orthogonal(a: &Rect, b: &Rect, off: f32) -> Vec<Point> {
    const M: f32 = 8.0;
    let clamp_x = |x: f32, r: &Rect| x.clamp(r.x + M, (r.x + r.w - M).max(r.x + M));
    let clamp_y = |y: f32, r: &Rect| y.clamp(r.y + M, (r.y + r.h - M).max(r.y + M));

    // Facing vertically (overlapping x ranges) -> vertical line.
    let lo = a.x.max(b.x);
    let hi = (a.x + a.w).min(b.x + b.w);
    if hi - lo >= 2.0 * M && (a.y + a.h <= b.y || b.y + b.h <= a.y) {
        let x = ((lo + hi) / 2.0 + off).clamp(lo + M / 2.0, hi - M / 2.0);
        return if a.y + a.h <= b.y {
            vec![Point::new(x, a.y + a.h), Point::new(x, b.y)]
        } else {
            vec![Point::new(x, a.y), Point::new(x, b.y + b.h)]
        };
    }
    // Facing horizontally (overlapping y ranges) -> horizontal line.
    let lo = a.y.max(b.y);
    let hi = (a.y + a.h).min(b.y + b.h);
    if hi - lo >= 2.0 * M && (a.x + a.w <= b.x || b.x + b.w <= a.x) {
        let y = ((lo + hi) / 2.0 + off).clamp(lo + M / 2.0, hi - M / 2.0);
        return if a.x + a.w <= b.x {
            vec![Point::new(a.x + a.w, y), Point::new(b.x, y)]
        } else {
            vec![Point::new(a.x, y), Point::new(b.x + b.w, y)]
        };
    }
    let gap_x = (b.x - (a.x + a.w)).max(a.x - (b.x + b.w));
    let gap_y = (b.y - (a.y + a.h)).max(a.y - (b.y + b.h));
    if gap_x >= gap_y && gap_x > 0.0 {
        // Horizontal Z: leave from the facing sides, bend at the middle x.
        let (xa, xb) = if a.x + a.w <= b.x { (a.x + a.w, b.x) } else { (a.x, b.x + b.w) };
        let ya = clamp_y(a.center().y + off, a);
        let yb = clamp_y(b.center().y + off, b);
        let xm = (xa + xb) / 2.0 + off;
        vec![Point::new(xa, ya), Point::new(xm, ya), Point::new(xm, yb), Point::new(xb, yb)]
    } else if gap_y > 0.0 {
        let (ya, yb) = if a.y + a.h <= b.y { (a.y + a.h, b.y) } else { (a.y, b.y + b.h) };
        let xa = clamp_x(a.center().x + off, a);
        let xb = clamp_x(b.center().x + off, b);
        let ym = (ya + yb) / 2.0 + off;
        vec![Point::new(xa, ya), Point::new(xa, ym), Point::new(xb, ym), Point::new(xb, yb)]
    } else {
        // Overlapping tables: straight line between the centers.
        vec![a.center(), b.center()]
    }
}

/// Remembers computed routes so that only references whose inputs changed
/// (e.g. near a table being dragged) are routed again.
#[derive(Debug, Default)]
pub struct RouteCache {
    entries: HashMap<Id, (RouteKey, Vec<Point>)>,
}

#[derive(Debug, Clone, PartialEq)]
struct RouteKey {
    child: Rect,
    parent: Rect,
    slot: f32,
    orthogonal: bool,
    waypoints: Vec<Point>,
    obstacles: Vec<Rect>,
}

/// Computes the layout of all tables and references.
pub fn layout(d: &Diagram) -> Layout {
    layout_cached(d, &mut RouteCache::default())
}

/// [`layout`], reusing unchanged routes from `cache`.
pub fn layout_cached(d: &Diagram, cache: &mut RouteCache) -> Layout {
    let fks = crate::ops::fk_columns(d);
    let tables: HashMap<Id, TableLayout> =
        d.tables.iter().map(|t| (t.id, layout_table(d, t, fks.get(&t.id)))).collect();

    // Group parallel references (same unordered pair of tables) to spread them out.
    let mut groups: HashMap<(Id, Id), Vec<Id>> = HashMap::new();
    for r in &d.references {
        let key = if r.parent <= r.child { (r.parent, r.child) } else { (r.child, r.parent) };
        groups.entry(key).or_default().push(r.id);
    }
    let mut references = HashMap::new();
    let mut new_cache = HashMap::new();
    for r in &d.references {
        let (Some(c), Some(p)) = (tables.get(&r.child), tables.get(&r.parent)) else { continue };
        let key = if r.parent <= r.child { (r.parent, r.child) } else { (r.child, r.parent) };
        let group = &groups[&key];
        let idx = group.iter().position(|id| *id == r.id).unwrap_or(0) as f32;
        let slot = if r.parent == r.child {
            idx
        } else {
            // Keep the offset direction stable regardless of which end is the child.
            let s = idx - (group.len() as f32 - 1.0) / 2.0;
            if r.parent <= r.child { s } else { -s }
        };
        let orthogonal = d.display.orthogonal_references;
        let all: Vec<Rect> = if orthogonal && r.waypoints.is_empty() && r.parent != r.child {
            tables.values().filter(|t| t.id != r.child && t.id != r.parent).map(|t| t.rect).collect()
        } else {
            Vec::new()
        };
        let key = RouteKey {
            child: c.rect,
            parent: p.rect,
            slot,
            orthogonal,
            waypoints: r.waypoints.clone(),
            obstacles: crate::route::nearby_obstacles(&c.rect, &p.rect, &all),
        };
        let points = match cache.entries.get(&r.id) {
            Some((k, pts)) if *k == key => pts.clone(),
            _ => route_reference(r, &c.rect, &p.rect, slot, orthogonal, &all),
        };
        new_cache.insert(r.id, (key, points.clone()));
        references.insert(r.id, ReferenceLayout { id: r.id, points });
    }
    cache.entries = new_cache;
    Layout { tables, references }
}

// ---------------------------------------------------------------------------
// Display list
// ---------------------------------------------------------------------------

pub fn shape_prims(s: &Shape, out: &mut Vec<Prim>) {
    let stroke = (s.stroke.a() > 0 && s.stroke_width > 0.0).then_some((s.stroke, s.stroke_width));
    let r = s.rect;
    match s.kind {
        ShapeKind::Rectangle => out.push(Prim::Rect { rect: r, fill: s.fill, stroke, radius: 0.0 }),
        ShapeKind::RoundedRectangle => {
            out.push(Prim::Rect { rect: r, fill: s.fill, stroke, radius: (r.w.min(r.h) * 0.2).min(16.0) })
        }
        ShapeKind::Ellipse => out.push(Prim::Ellipse { rect: r, fill: s.fill, stroke }),
        ShapeKind::Note => {
            let f = 12.0f32.min(r.w / 2.0).min(r.h / 2.0);
            out.push(Prim::Polygon {
                points: vec![
                    Point::new(r.x, r.y),
                    Point::new(r.x + r.w - f, r.y),
                    Point::new(r.x + r.w, r.y + f),
                    Point::new(r.x + r.w, r.y + r.h),
                    Point::new(r.x, r.y + r.h),
                ],
                fill: s.fill,
                stroke,
            });
            out.push(Prim::Polygon {
                points: vec![
                    Point::new(r.x + r.w - f, r.y),
                    Point::new(r.x + r.w - f, r.y + f),
                    Point::new(r.x + r.w, r.y + f),
                ],
                fill: s.fill.mix(Color::BLACK, 0.12),
                stroke,
            });
        }
        ShapeKind::Text => {
            if let Some(st) = stroke {
                out.push(Prim::Rect { rect: r, fill: s.fill, stroke: Some(st), radius: 0.0 });
            } else if s.fill.a() > 0 {
                out.push(Prim::Rect { rect: r, fill: s.fill, stroke: None, radius: 0.0 });
            }
        }
    }
    if !s.text.is_empty() {
        let lines: Vec<&str> = s.text.lines().collect();
        let lh = s.font_size * 1.3;
        let top_left = matches!(s.kind, ShapeKind::Note | ShapeKind::Text);
        let total = lines.len() as f32 * lh;
        let y0 = if top_left { r.y + 6.0 + lh / 2.0 } else { r.center().y - total / 2.0 + lh / 2.0 };
        for (i, l) in lines.iter().enumerate() {
            let (x, align) = if top_left { (r.x + 6.0, Align::Left) } else { (r.center().x, Align::Center) };
            out.push(Prim::Text {
                pos: Point::new(x, y0 + i as f32 * lh),
                text: (*l).to_string(),
                size: s.font_size,
                color: s.text_color,
                align,
                underline: false,
            });
        }
    }
}

pub fn table_prims(t: &Table, l: &TableLayout, out: &mut Vec<Prim>) {
    let r = l.rect;
    let border = t.color.mix(Color::BLACK, 0.3);
    let body = t.color.mix(Color::WHITE, 0.9);
    out.push(Prim::Rect { rect: r.translate(Point::new(3.0, 3.0)), fill: Color::rgba(0, 0, 0, 28), stroke: None, radius: 2.0 });
    out.push(Prim::Rect { rect: r, fill: body, stroke: None, radius: 0.0 });
    out.push(Prim::Rect { rect: l.header_rect(), fill: t.color, stroke: None, radius: 0.0 });
    out.push(Prim::Rect { rect: r, fill: Color::TRANSPARENT, stroke: Some((border, 1.0)), radius: 0.0 });
    out.push(Prim::Polyline {
        points: vec![Point::new(r.x, r.y + HEADER_H), Point::new(r.x + r.w, r.y + HEADER_H)],
        color: border,
        width: 1.0,
        dashed: false,
    });
    out.push(Prim::Text {
        pos: Point::new(r.center().x, r.y + HEADER_H / 2.0),
        text: l.header.clone(),
        size: FONT_SIZE,
        color: t.color.contrasting_text(),
        align: Align::Center,
        underline: false,
    });
    let text = Color::rgb(0x1e, 0x22, 0x28);
    let muted = Color::rgb(0x5a, 0x63, 0x70);
    let flag_color = t.color.mix(Color::BLACK, 0.35);
    for row in &l.rows {
        let mut push = |x: f32, s: &str, color: Color, underline: bool| {
            if !s.is_empty() {
                out.push(Prim::Text {
                    pos: Point::new(x, row.y),
                    text: s.to_string(),
                    size: FONT_SIZE,
                    color,
                    align: Align::Left,
                    underline,
                });
            }
        };
        push(l.x_name, &row.name, text, row.is_pk);
        push(l.x_type, &row.data_type, muted, false);
        push(l.x_flags, &row.flags, flag_color, false);
        push(l.x_null, &row.null_text, muted, false);
    }
}

pub fn reference_prims(d: &Diagram, r: &Reference, rl: &ReferenceLayout, out: &mut Vec<Prim>) {
    let pts = &rl.points;
    if pts.len() < 2 {
        return;
    }
    let card = r.cardinality(d);
    out.push(Prim::Polyline { points: pts.clone(), color: LINE_COLOR, width: 1.2, dashed: !card.mandatory });

    // Arrow head pointing at the parent.
    let tip = *pts.last().unwrap();
    let prev = pts[pts.len() - 2];
    let dir = tip.sub(prev).normalized();
    let n = dir.perp();
    let base = tip.sub(dir.scale(10.0));
    out.push(Prim::Polygon {
        points: vec![tip, base.add(n.scale(4.5)), base.sub(n.scale(4.5))],
        fill: LINE_COLOR,
        stroke: None,
    });

    if d.display.show_reference_names && !r.name.is_empty() {
        // Label at the middle of the longest segment.
        let (a, b) = pts
            .windows(2)
            .map(|w| (w[0], w[1]))
            .max_by(|x, y| x.0.dist(x.1).total_cmp(&y.0.dist(y.1)))
            .unwrap();
        let mid = lerp(a, b, 0.5);
        let seg = b.sub(a).normalized();
        // Place the label above horizontal-ish lines and beside vertical-ish ones.
        let (pos, align) = if seg.x.abs() >= seg.y.abs() {
            (mid.add(Point::new(0.0, -8.0)), Align::Center)
        } else {
            (mid.add(Point::new(6.0, 0.0)), Align::Left)
        };
        out.push(Prim::Text { pos, text: r.name.clone(), size: SMALL_FONT_SIZE, color: LINE_COLOR, align, underline: false });
    }

    if d.display.show_cardinality {
        let label = |at: Point, toward: Point, s: &str, out: &mut Vec<Prim>| {
            let dir = toward.sub(at).normalized();
            let p = at.add(dir.scale(20.0)).add(dir.perp().scale(11.0));
            out.push(Prim::Text {
                pos: p,
                text: s.into(),
                size: SMALL_FONT_SIZE,
                color: LINE_COLOR,
                align: Align::Center,
                underline: false,
            });
        };
        label(pts[0], pts[1], card.child_label(), out);
        label(tip, prev, card.parent_label(), out);
    }
}

/// Builds the full display list: shapes (behind), references, then tables.
pub fn build(d: &Diagram, layout: &Layout) -> Vec<Prim> {
    let mut out = Vec::new();
    for s in &d.shapes {
        shape_prims(s, &mut out);
    }
    for r in &d.references {
        if let Some(rl) = layout.references.get(&r.id) {
            reference_prims(d, r, rl, &mut out);
        }
    }
    for t in &d.tables {
        if let Some(tl) = layout.tables.get(&t.id) {
            table_prims(t, tl, &mut out);
        }
    }
    out
}

/// Bounding box of a display list, including (estimated) text extents.
pub fn prims_bounds(prims: &[Prim]) -> Option<Rect> {
    let mut acc: Option<Rect> = None;
    let mut add = |r: Rect| acc = Some(acc.map_or(r, |a| a.union(&r)));
    for p in prims {
        match p {
            Prim::Rect { rect, stroke, .. } | Prim::Ellipse { rect, stroke, .. } => {
                add(rect.expand(stroke.map_or(0.0, |s| s.1 / 2.0)))
            }
            Prim::Polyline { points, width, .. } => points.iter().for_each(|q| add(Rect::new(q.x, q.y, 0.0, 0.0).expand(*width))),
            Prim::Polygon { points, .. } => points.iter().for_each(|q| add(Rect::new(q.x, q.y, 0.0, 0.0))),
            Prim::Text { pos, text, size, align, .. } => {
                let w = text_width(text, *size);
                let x = match align {
                    Align::Left => pos.x,
                    Align::Center => pos.x - w / 2.0,
                    Align::Right => pos.x - w,
                };
                add(Rect::new(x, pos.y - size * 0.65, w, size * 1.3));
            }
        }
    }
    acc
}
