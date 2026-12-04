//! Naming helpers for generated objects (foreign key columns…).

/// Irregular English plurals common in database schemas.
const IRREGULAR: &[(&str, &str)] = &[
    ("people", "person"),
    ("children", "child"),
    ("men", "man"),
    ("women", "woman"),
    ("mice", "mouse"),
    ("geese", "goose"),
    ("feet", "foot"),
    ("teeth", "tooth"),
    ("indices", "index"),
    ("vertices", "vertex"),
    ("matrices", "matrix"),
    ("appendices", "appendix"),
    ("analyses", "analysis"),
    ("theses", "thesis"),
    ("crises", "crisis"),
    ("criteria", "criterion"),
    ("phenomena", "phenomenon"),
];

/// Words that are the same in singular and plural, or that only look plural.
const UNCHANGED: &[&str] = &["series", "species", "news", "data", "metadata", "status", "bus", "gas", "alias", "canvas"];

/// Singular form of an English noun (best effort): `rigs` → `rig`,
/// `categories` → `category`, `addresses` → `address`, `people` → `person`.
/// Words that do not look plural are returned unchanged.
pub fn singular_word(word: &str) -> String {
    let lower = word.to_ascii_lowercase();
    let result: String = if let Some((_, s)) = IRREGULAR.iter().find(|(p, _)| *p == lower) {
        s.to_string()
    } else if UNCHANGED.contains(&lower.as_str()) || lower.len() <= 2 {
        lower.clone()
    } else if let Some(stem) = lower.strip_suffix("ies").filter(|s| s.len() >= 2) {
        format!("{stem}y")
    } else if lower.ends_with("sses") || lower.ends_with("xes") || lower.ends_with("ches") || lower.ends_with("shes") || lower.ends_with("zzes") {
        lower[..lower.len() - 2].to_string()
    } else if lower.ends_with("uses") && !lower.ends_with("ouses") {
        // statuses → status, bonuses → bonus (but houses → house)
        lower[..lower.len() - 2].to_string()
    } else if lower.ends_with("ss") || lower.ends_with("us") || lower.ends_with("is") {
        lower.clone()
    } else if let Some(stem) = lower.strip_suffix('s') {
        stem.to_string()
    } else {
        lower.clone()
    };
    if result == lower {
        return word.to_string();
    }
    // Keep the casing style of the input.
    if word.chars().all(|c| !c.is_ascii_lowercase()) {
        result.to_ascii_uppercase()
    } else if word.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
        let mut c = result.chars();
        c.next().map(|f| f.to_ascii_uppercase().to_string() + c.as_str()).unwrap_or_default()
    } else {
        result
    }
}

/// Singular form of a table name: only its last word changes
/// (`order_items` → `order_item`, `rigs` → `rig`).
pub fn singular_table_name(name: &str) -> String {
    match name.rfind('_') {
        Some(i) if i + 1 < name.len() => format!("{}{}", &name[..=i], singular_word(&name[i + 1..])),
        _ => singular_word(name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn singulars() {
        for (p, s) in [
            ("rigs", "rig"),
            ("wells", "well"),
            ("customers", "customer"),
            ("categories", "category"),
            ("addresses", "address"),
            ("boxes", "box"),
            ("matches", "match"),
            ("statuses", "status"),
            ("warehouses", "warehouse"),
            ("people", "person"),
            ("indices", "index"),
            ("series", "series"),
            ("status", "status"),
            ("address", "address"),
            ("analysis", "analysis"),
            ("data", "data"),
            ("employee", "employee"),
            ("Rigs", "Rig"),
            ("RIGS", "RIG"),
        ] {
            assert_eq!(singular_word(p), s, "{p}");
        }
        assert_eq!(singular_table_name("order_items"), "order_item");
        assert_eq!(singular_table_name("customer_profiles"), "customer_profile");
        assert_eq!(singular_table_name("product_categories"), "product_category");
    }
}
