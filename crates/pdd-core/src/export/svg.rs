//! SVG export, rendered from the same display list as the canvas.

use std::fmt::Write as _;

use crate::geom::{Point, Rect};
use crate::model::{Color, Diagram};
use crate::scene::{self, Align, Prim};

pub const FONT_FAMILY: &str = "Hack, 'DejaVu Sans Mono', Menlo, Consolas, monospace";
pub const MARGIN: f32 = 20.0;

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn paint(attr: &str, c: Color) -> String {
    if c.a() == 0 {
        format!(r#" {attr}="none""#)
    } else if c.a() == 255 {
        format!(r#" {attr}="{}""#, c.to_hex())
    } else {
        format!(r#" {attr}="{}" {attr}-opacity="{:.3}""#, c.to_hex(), c.a() as f32 / 255.0)
    }
}

fn stroke(s: Option<(Color, f32)>) -> String {
    match s {
        Some((c, w)) => format!("{} stroke-width=\"{w}\"", paint("stroke", c)),
        None => " stroke=\"none\"".into(),
    }
}

fn points(pts: &[Point]) -> String {
    pts.iter().map(|p| format!("{:.2},{:.2}", p.x, p.y)).collect::<Vec<_>>().join(" ")
}

/// Area covered by the diagram, including the export margin.
pub fn export_bounds(prims: &[Prim]) -> Rect {
    scene::prims_bounds(prims).unwrap_or(Rect::new(0.0, 0.0, 200.0, 100.0)).expand(MARGIN)
}

/// Renders the whole diagram as a standalone SVG document.
pub fn to_svg(d: &Diagram) -> String {
    let layout = scene::layout(d);
    let prims = scene::build(d, &layout);
    let b = export_bounds(&prims);
    let mut out = String::new();
    let _ = writeln!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="{x} {y} {w} {h}" font-family="{FONT_FAMILY}">"#,
        x = b.x.floor(),
        y = b.y.floor(),
        w = b.w.ceil(),
        h = b.h.ceil()
    );
    let _ = writeln!(out, "<title>{}</title>", esc(&d.name));
    let _ = writeln!(
        out,
        r##"<rect x="{}" y="{}" width="{}" height="{}" fill="#ffffff"/>"##,
        b.x.floor(),
        b.y.floor(),
        b.w.ceil(),
        b.h.ceil()
    );
    for p in &prims {
        match p {
            Prim::Rect { rect, fill, stroke: s, radius } => {
                let _ = writeln!(
                    out,
                    r#"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" rx="{radius}"{}{}/>"#,
                    rect.x,
                    rect.y,
                    rect.w,
                    rect.h,
                    paint("fill", *fill),
                    stroke(*s)
                );
            }
            Prim::Ellipse { rect, fill, stroke: s } => {
                let c = rect.center();
                let _ = writeln!(
                    out,
                    r#"<ellipse cx="{:.2}" cy="{:.2}" rx="{:.2}" ry="{:.2}"{}{}/>"#,
                    c.x,
                    c.y,
                    rect.w / 2.0,
                    rect.h / 2.0,
                    paint("fill", *fill),
                    stroke(*s)
                );
            }
            Prim::Polyline { points: pts, color, width, dashed } => {
                let dash = if *dashed { r#" stroke-dasharray="6 4""# } else { "" };
                let _ = writeln!(
                    out,
                    r#"<polyline points="{}" fill="none"{} stroke-width="{width}"{dash}/>"#,
                    points(pts),
                    paint("stroke", *color)
                );
            }
            Prim::Polygon { points: pts, fill, stroke: s } => {
                let _ = writeln!(out, r#"<polygon points="{}"{}{}/>"#, points(pts), paint("fill", *fill), stroke(*s));
            }
            Prim::Text { pos, text, size, color, align, underline } => {
                let anchor = match align {
                    Align::Left => "start",
                    Align::Center => "middle",
                    Align::Right => "end",
                };
                let deco = if *underline { r#" text-decoration="underline""# } else { "" };
                // `pos.y` is the vertical center of the line; convert to the baseline.
                let _ = writeln!(
                    out,
                    r#"<text x="{:.2}" y="{:.2}" font-size="{size}" text-anchor="{anchor}" xml:space="preserve"{}{deco}>{}</text>"#,
                    pos.x,
                    pos.y + size * 0.35,
                    paint("fill", *color),
                    esc(text)
                );
            }
        }
    }
    out.push_str("</svg>\n");
    out
}
