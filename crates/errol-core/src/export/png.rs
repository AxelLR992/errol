//! PNG export: rasterises the SVG export with `resvg`.

use resvg::{tiny_skia, usvg};

/// Renders the diagram as PNG bytes. `scale` multiplies the resolution
/// (1.0 = one pixel per diagram unit).
pub fn to_png(d: &crate::model::Diagram, scale: f32) -> Result<Vec<u8>, String> {
    let svg = super::svg::to_svg(d);
    let mut opt = usvg::Options { font_family: "Hack".into(), ..Default::default() };
    // Load the exact font the editor uses so the output matches the canvas,
    // plus system fonts as a fallback for characters Hack lacks.
    opt.fontdb_mut().load_font_data(epaint_default_fonts::HACK_REGULAR.to_vec());
    opt.fontdb_mut().load_system_fonts();
    let tree = usvg::Tree::from_str(&svg, &opt).map_err(|e| e.to_string())?;
    let size = tree.size();
    let scale = scale.clamp(0.1, 8.0);
    let w = (size.width() * scale).ceil() as u32;
    let h = (size.height() * scale).ceil() as u32;
    let mut pixmap = tiny_skia::Pixmap::new(w.max(1), h.max(1))
        .ok_or_else(|| format!("Image too large: {w}×{h} pixels"))?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    pixmap.encode_png().map_err(|e| e.to_string())
}
