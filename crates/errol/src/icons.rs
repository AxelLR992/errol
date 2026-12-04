//! Toolbox: tools and their vector-painted icons.

use egui::{pos2, vec2, Color32, Painter, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui};
use errol_core::ShapeKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Pointer,
    Table,
    Reference,
    Shape(ShapeKind),
}

impl Tool {
    pub const ALL: [Tool; 8] = [
        Tool::Pointer,
        Tool::Table,
        Tool::Reference,
        Tool::Shape(ShapeKind::Rectangle),
        Tool::Shape(ShapeKind::RoundedRectangle),
        Tool::Shape(ShapeKind::Ellipse),
        Tool::Shape(ShapeKind::Note),
        Tool::Shape(ShapeKind::Text),
    ];

    pub fn tooltip(self) -> &'static str {
        match self {
            Tool::Pointer => "Pointer (Esc)\nSelect, move and resize objects",
            Tool::Table => "Table (T)\nClick on the diagram to create a table",
            Tool::Reference => "Reference (R)\nDrag from the child table to the parent table to create a foreign key",
            Tool::Shape(ShapeKind::Rectangle) => "Rectangle\nClick or drag to draw",
            Tool::Shape(ShapeKind::RoundedRectangle) => "Rounded rectangle\nClick or drag to draw",
            Tool::Shape(ShapeKind::Ellipse) => "Ellipse\nClick or drag to draw",
            Tool::Shape(ShapeKind::Note) => "Note\nClick or drag to draw",
            Tool::Shape(ShapeKind::Text) => "Text\nClick or drag to draw",
        }
    }
}

/// A square toolbar button with a painted icon.
pub fn tool_button(ui: &mut Ui, tool: Tool, selected: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(30.0, 28.0), Sense::click());
    let v = ui.visuals();
    if selected {
        ui.painter().rect(rect, 4.0, v.selection.bg_fill, v.selection.stroke, StrokeKind::Inside);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, 4.0, v.widgets.hovered.weak_bg_fill);
    }
    let color = if selected { v.selection.stroke.color } else { v.text_color() };
    paint(ui.painter(), rect.shrink2(vec2(7.0, 6.0)), tool, color);
    resp.on_hover_text(tool.tooltip())
}

fn paint(p: &Painter, r: Rect, tool: Tool, c: Color32) {
    let s = Stroke::new(1.4, c);
    match tool {
        Tool::Pointer => {
            let pts = vec![
                pos2(r.left() + 2.0, r.top()),
                pos2(r.left() + 2.0, r.bottom() - 2.0),
                pos2(r.left() + 6.0, r.bottom() - 6.0),
                pos2(r.left() + 9.5, r.bottom()),
                pos2(r.left() + 11.5, r.bottom() - 1.0),
                pos2(r.left() + 8.0, r.bottom() - 7.0),
                pos2(r.left() + 13.0, r.bottom() - 7.5),
            ];
            p.add(Shape::closed_line(pts, s));
        }
        Tool::Table => {
            p.rect_stroke(r, 1.0, s, StrokeKind::Middle);
            p.rect_filled(Rect::from_min_max(r.min, pos2(r.right(), r.top() + 5.0)), 1.0, c);
            for y in [r.top() + 9.0, r.top() + 13.0] {
                p.line_segment([pos2(r.left() + 3.0, y), pos2(r.right() - 3.0, y)], Stroke::new(1.0, c));
            }
        }
        Tool::Reference => {
            let a = pos2(r.left(), r.bottom());
            let b = pos2(r.right(), r.top());
            p.line_segment([a, b], s);
            let dir = (b - a).normalized();
            let n = vec2(-dir.y, dir.x);
            let base = b - dir * 6.0;
            p.add(Shape::convex_polygon(vec![b, base + n * 3.5, base - n * 3.5], c, Stroke::NONE));
        }
        Tool::Shape(kind) => match kind {
            errol_core::ShapeKind::Rectangle => {
                p.rect_stroke(r.shrink2(vec2(0.0, 2.0)), 0.0, s, StrokeKind::Middle);
            }
            errol_core::ShapeKind::RoundedRectangle => {
                p.rect_stroke(r.shrink2(vec2(0.0, 2.0)), 4.0, s, StrokeKind::Middle);
            }
            errol_core::ShapeKind::Ellipse => {
                p.add(Shape::ellipse_stroke(r.center(), r.size() / 2.0 - vec2(0.0, 1.5), s));
            }
            errol_core::ShapeKind::Note => {
                let f = 5.0;
                p.add(Shape::closed_line(
                    vec![
                        r.left_top(),
                        pos2(r.right() - f, r.top()),
                        pos2(r.right(), r.top() + f),
                        r.right_bottom(),
                        r.left_bottom(),
                    ],
                    s,
                ));
                p.line_segment([pos2(r.right() - f, r.top()), pos2(r.right() - f, r.top() + f)], s);
                p.line_segment([pos2(r.right() - f, r.top() + f), pos2(r.right(), r.top() + f)], s);
            }
            errol_core::ShapeKind::Text => {
                p.text(r.center(), egui::Align2::CENTER_CENTER, "T", egui::FontId::proportional(15.0), c);
            }
        },
    }
}
