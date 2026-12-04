//! "Check Model": validates a diagram before generating SQL, like PowerDesigner's
//! Check Model command. Generic rules live here; engine-specific ones are provided
//! by [`crate::dialect::Dialect::check`].

use std::collections::HashMap;

use crate::dialect::Dialect;
use crate::model::{Diagram, Id};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Issue {
    pub severity: Severity,
    /// The object (table or reference) the issue is about.
    pub object: Option<Id>,
    pub message: String,
}

impl Issue {
    pub fn new(severity: Severity, object: Id, message: impl Into<String>) -> Self {
        Issue { severity, object: Some(object), message: message.into() }
    }
}

/// Runs every check (generic + dialect) and returns the issues, errors first.
pub fn check_model(d: &Diagram, dialect: &dyn Dialect) -> Vec<Issue> {
    let mut issues = Vec::new();
    let e = |id: Id, m: String| Issue::new(Severity::Error, id, m);
    let w = |id: Id, m: String| Issue::new(Severity::Warning, id, m);
    let schema_of = |s: &str| {
        if s.trim().is_empty() {
            dialect.default_schema().to_string()
        } else {
            s.trim().to_ascii_lowercase()
        }
    };

    // Tables ------------------------------------------------------------------
    let mut table_names: HashMap<(String, String), Id> = HashMap::new();
    // Indexes and PK/UNIQUE constraints share one namespace per schema in most engines.
    let mut relation_names: HashMap<(String, String), String> = HashMap::new();
    let mut add_relation_name = |issues: &mut Vec<Issue>, id: Id, schema: String, name: &str, what: String| {
        if name.trim().is_empty() {
            return;
        }
        let key = (schema, name.trim().to_ascii_lowercase());
        if let Some(prev) = relation_names.get(&key) {
            issues.push(Issue::new(
                Severity::Error,
                id,
                format!("{what}: name '{}' is already used by {prev}", name.trim()),
            ));
        } else {
            relation_names.insert(key, what);
        }
    };

    for t in &d.tables {
        let tq = t.qualified_name();
        let schema = schema_of(&t.schema);
        if t.name.trim().is_empty() {
            issues.push(e(t.id, "A table has no name".into()));
        } else {
            let key = (schema.clone(), t.name.trim().to_ascii_lowercase());
            if table_names.insert(key, t.id).is_some() {
                issues.push(e(t.id, format!("Table '{tq}': duplicate table name")));
            }
        }
        if t.columns.is_empty() {
            issues.push(w(t.id, format!("Table '{tq}': has no columns")));
        }
        if t.primary_key.as_ref().is_none_or(|k| k.columns.is_empty()) {
            issues.push(w(t.id, format!("Table '{tq}': has no primary key")));
        }
        let mut col_names: HashMap<String, ()> = HashMap::new();
        for c in &t.columns {
            if c.name.trim().is_empty() {
                issues.push(e(t.id, format!("Table '{tq}': a column has no name")));
            } else if col_names.insert(c.name.trim().to_ascii_lowercase(), ()).is_some() {
                issues.push(e(t.id, format!("Table '{tq}': duplicate column '{}'", c.name)));
            }
            if c.data_type.name.trim().is_empty() {
                issues.push(e(t.id, format!("Column '{tq}.{}': no data type", c.name)));
            }
        }
        let keys = t.primary_key.iter().map(|k| ("Primary key", k)).chain(t.unique_keys.iter().map(|k| ("Unique key", k)));
        for (what, k) in keys {
            if k.columns.is_empty() {
                issues.push(e(t.id, format!("{what} '{}' on '{tq}': has no columns", k.name)));
            }
            if k.columns.iter().any(|c| t.column(*c).is_none()) {
                issues.push(e(t.id, format!("{what} '{}' on '{tq}': refers to a missing column", k.name)));
            }
            add_relation_name(&mut issues, t.id, schema.clone(), &k.name, format!("{what} '{}' on '{tq}'", k.name));
        }
        // Unique keys identical to the PK or to each other.
        let mut key_sets: Vec<Vec<Id>> = t.primary_key.iter().map(|k| sorted(&k.columns)).collect();
        for k in &t.unique_keys {
            let s = sorted(&k.columns);
            if key_sets.contains(&s) {
                issues.push(w(t.id, format!("Unique key '{}' on '{tq}': duplicates another key", k.name)));
            }
            key_sets.push(s);
        }
        for i in &t.indexes {
            if i.name.trim().is_empty() {
                issues.push(w(t.id, format!("Table '{tq}': an index has no name")));
            }
            if i.columns.is_empty() {
                issues.push(e(t.id, format!("Index '{}' on '{tq}': has no columns", i.name)));
            }
            for ic in &i.columns {
                match (ic.column, &ic.expression) {
                    (Some(c), _) if t.column(c).is_none() => {
                        issues.push(e(t.id, format!("Index '{}' on '{tq}': refers to a missing column", i.name)))
                    }
                    (None, None) => issues.push(e(t.id, format!("Index '{}' on '{tq}': empty element", i.name))),
                    (None, Some(x)) if x.trim().is_empty() => {
                        issues.push(e(t.id, format!("Index '{}' on '{tq}': empty expression", i.name)))
                    }
                    _ => {}
                }
            }
            add_relation_name(&mut issues, t.id, schema.clone(), &i.name, format!("Index '{}' on '{tq}'", i.name));
        }
    }

    // References --------------------------------------------------------------
    let mut ref_names: HashMap<(Id, String), ()> = HashMap::new();
    for r in &d.references {
        let (Some(parent), Some(child)) = (d.table(r.parent), d.table(r.child)) else {
            issues.push(e(r.id, format!("Reference '{}': parent or child table is missing", r.name)));
            continue;
        };
        let rn = format!("Reference '{}' ({} → {})", r.name, child.name, parent.name);
        if !r.name.trim().is_empty() && ref_names.insert((child.id, r.name.trim().to_ascii_lowercase()), ()).is_some() {
            issues.push(e(r.id, format!("{rn}: duplicate constraint name in table '{}'", child.name)));
        }
        if r.joins.is_empty() {
            issues.push(e(r.id, format!("{rn}: has no join columns")));
            continue;
        }
        let mut broken = false;
        for j in &r.joins {
            match (parent.column(j.parent_column), child.column(j.child_column)) {
                (Some(pc), Some(cc)) => {
                    if !dialect.types_compatible(&pc.data_type, &cc.data_type) {
                        issues.push(e(
                            r.id,
                            format!(
                                "{rn}: '{}.{}' ({}) and '{}.{}' ({}) have different data types",
                                parent.name, pc.name, pc.data_type, child.name, cc.name, cc.data_type
                            ),
                        ));
                    }
                    if r.on_delete == crate::model::RefAction::SetNull && cc.mandatory {
                        issues.push(w(
                            r.id,
                            format!("{rn}: ON DELETE SET NULL on mandatory column '{}'", cc.name),
                        ));
                    }
                }
                _ => {
                    broken = true;
                    issues.push(e(r.id, format!("{rn}: a join refers to a missing column")));
                }
            }
        }
        if !broken {
            // The referenced columns must match the parent PK or a UNIQUE constraint.
            let referenced = sorted(&r.joins.iter().map(|j| j.parent_column).collect::<Vec<_>>());
            let ok = parent.primary_key.iter().chain(parent.unique_keys.iter()).any(|k| sorted(&k.columns) == referenced);
            if !ok {
                issues.push(e(
                    r.id,
                    format!("{rn}: referenced columns of '{}' are not its primary key or a unique key", parent.name),
                ));
            }
        }
    }

    issues.extend(dialect.check(d));
    issues.sort_by_key(|i| i.severity);
    issues
}

fn sorted(v: &[Id]) -> Vec<Id> {
    let mut v = v.to_vec();
    v.sort_unstable();
    v
}
