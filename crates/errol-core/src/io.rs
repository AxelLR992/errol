//! Loading and saving diagrams (`*.errol.json`).

use std::path::Path;

use crate::model::{Diagram, FORMAT_VERSION};

pub const FILE_EXTENSION: &str = "errol.json";

pub fn to_json(d: &Diagram) -> String {
    serde_json::to_string_pretty(d).expect("diagram serialisation cannot fail")
}

pub fn from_json(s: &str) -> Result<Diagram, String> {
    let value: serde_json::Value = serde_json::from_str(s).map_err(|e| format!("Invalid JSON: {e}"))?;
    let version = value.get("format_version").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    if version > FORMAT_VERSION {
        return Err(format!(
            "This file was written by a newer version of the application (format {version}, supported {FORMAT_VERSION})"
        ));
    }
    let value = migrate(value, version)?;
    let mut d: Diagram = serde_json::from_value(value).map_err(|e| format!("Invalid diagram file: {e}"))?;
    d.format_version = FORMAT_VERSION;
    Ok(d)
}

/// Upgrades older file formats to the current one. Add a step here for each
/// new `FORMAT_VERSION`.
fn migrate(value: serde_json::Value, from: u32) -> Result<serde_json::Value, String> {
    match from {
        0 => Err("Not a diagram file (missing 'format_version')".into()),
        _ => Ok(value),
    }
}

pub fn load(path: &Path) -> Result<Diagram, String> {
    let s = std::fs::read_to_string(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    from_json(&s)
}

/// Writes atomically (temporary file + rename) so a crash never leaves a
/// truncated diagram behind.
pub fn save(d: &Diagram, path: &Path) -> Result<(), String> {
    write_atomic(path, to_json(d).as_bytes())
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension("tmp~");
    std::fs::write(&tmp, bytes).map_err(|e| format!("Cannot write {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("Cannot write {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::*;
    use crate::geom::Point;

    #[test]
    fn roundtrip() {
        let mut d = Diagram::default();
        let mut t = Table::new("person", Point::new(10.0, 20.0));
        t.columns.push(Column::new("id", DataType::simple("bigint")));
        d.tables.push(t);
        d.shapes.push(Shape::new(ShapeKind::Note, crate::geom::Rect::new(0.0, 0.0, 100.0, 50.0)));
        let s = to_json(&d);
        assert_eq!(from_json(&s).unwrap(), d);
    }

    #[test]
    fn rejects_newer_format() {
        let s = format!("{{\"format_version\": {}}}", FORMAT_VERSION + 1);
        assert!(from_json(&s).unwrap_err().contains("newer"));
    }
}
