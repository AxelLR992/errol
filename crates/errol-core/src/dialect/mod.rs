//! Database engines ("DBMS" in PowerDesigner terms).
//!
//! Everything engine-specific sits behind the [`Dialect`] trait: the data type
//! catalogue, identifier rules, index methods, DDL generation and engine-specific
//! model checks. To add an engine, implement the trait in a new module and add it
//! to [`registry`].

pub mod postgres;

use crate::check::Issue;
use crate::model::{DataType, Diagram, Reference, Table};

pub const DEFAULT_DIALECT: &str = "postgresql";

/// All known dialects.
pub fn registry() -> &'static [&'static dyn Dialect] {
    static REGISTRY: &[&dyn Dialect] = &[&postgres::PostgreSql];
    REGISTRY
}

/// Looks up a dialect by id, falling back to the default one.
pub fn get(id: &str) -> &'static dyn Dialect {
    registry()
        .iter()
        .copied()
        .find(|d| d.id() == id)
        .unwrap_or_else(|| registry().iter().copied().find(|d| d.id() == DEFAULT_DIALECT).unwrap())
}

/// Shape of the parameters a data type accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeParams {
    /// No parameters (`integer`, `text`).
    None,
    /// A length (`varchar(n)`, `bit(n)`).
    Length,
    /// An optional fractional-second precision (`timestamp(p)`).
    Precision,
    /// Precision and scale (`numeric(p,s)`).
    PrecisionScale,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeCategory {
    Numeric,
    Character,
    Binary,
    DateTime,
    Boolean,
    Uuid,
    Json,
    Network,
    Geometric,
    TextSearch,
    BitString,
    Range,
    Other,
}

impl TypeCategory {
    pub fn label(self) -> &'static str {
        match self {
            TypeCategory::Numeric => "Numeric",
            TypeCategory::Character => "Character",
            TypeCategory::Binary => "Binary",
            TypeCategory::DateTime => "Date/time",
            TypeCategory::Boolean => "Boolean",
            TypeCategory::Uuid => "UUID",
            TypeCategory::Json => "JSON / XML",
            TypeCategory::Network => "Network",
            TypeCategory::Geometric => "Geometric",
            TypeCategory::TextSearch => "Text search",
            TypeCategory::BitString => "Bit string",
            TypeCategory::Range => "Range",
            TypeCategory::Other => "Other",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct TypeInfo {
    pub name: &'static str,
    pub category: TypeCategory,
    pub params: TypeParams,
    /// Other spellings accepted for this type (`int4` for `integer`…).
    pub aliases: &'static [&'static str],
    /// Can be used with an identity column.
    pub identity_capable: bool,
}

/// Options for SQL script generation (like PowerDesigner's "Generate Database").
#[derive(Debug, Clone, PartialEq)]
pub struct SqlOptions {
    pub drop_tables: bool,
    pub create_schemas: bool,
    pub if_not_exists: bool,
    pub comments: bool,
    pub indexes: bool,
    pub foreign_keys: bool,
    /// Quote every identifier, not only those that need it.
    pub quote_all: bool,
    /// Wrap the script in a transaction.
    pub transaction: bool,
    /// Generate only these tables and references (a selection); `None` = the
    /// whole diagram. A selected reference is generated even when its tables
    /// are not selected, so a foreign key can be added to existing tables.
    pub scope: Option<std::collections::HashSet<crate::model::Id>>,
}

impl SqlOptions {
    /// Whether the object with this id is part of the generated script.
    pub fn includes(&self, id: crate::model::Id) -> bool {
        self.scope.as_ref().is_none_or(|s| s.contains(&id))
    }
}

impl Default for SqlOptions {
    fn default() -> Self {
        SqlOptions {
            drop_tables: false,
            create_schemas: true,
            if_not_exists: false,
            comments: true,
            indexes: true,
            foreign_keys: true,
            quote_all: false,
            transaction: false,
            scope: None,
        }
    }
}

pub trait Dialect: Send + Sync {
    /// Stable id stored in the diagram file.
    fn id(&self) -> &'static str;
    /// Human readable name.
    fn name(&self) -> &'static str;

    /// Data types offered in the UI.
    fn data_types(&self) -> &'static [TypeInfo];

    /// Finds a type by name or alias (case-insensitive).
    fn type_info(&self, name: &str) -> Option<&'static TypeInfo> {
        let n = name.trim().to_ascii_lowercase();
        self.data_types().iter().find(|t| t.name == n || t.aliases.contains(&n.as_str()))
    }

    /// Default data type for a new column.
    fn default_column_type(&self) -> DataType;
    /// Default data type for a new surrogate primary key column.
    fn default_pk_type(&self) -> DataType;

    /// Index access methods; the first one is the default.
    fn index_methods(&self) -> &'static [&'static str];
    /// Whether `method` can be used for a UNIQUE index.
    fn method_supports_unique(&self, method: &str) -> bool;

    /// Name of the default schema (shown as a hint when a table has no schema).
    fn default_schema(&self) -> &'static str;
    fn max_identifier_length(&self) -> usize;
    fn is_reserved_word(&self, word: &str) -> bool;
    /// Quotes `ident` when needed (or always, when `force`).
    fn quote_ident(&self, ident: &str, force: bool) -> String;

    /// Data type a foreign key column must have to reference a column of type `parent`
    /// (e.g. `serial` → `integer`).
    fn fk_column_type(&self, parent: &DataType) -> DataType;
    /// Whether an FK column of type `child` can reference a column of type `parent`.
    fn types_compatible(&self, parent: &DataType, child: &DataType) -> bool;

    /// Full creation script for the diagram.
    fn generate_script(&self, diagram: &Diagram, options: &SqlOptions) -> String;
    /// DDL of a single table (table, comments and indexes), for property-sheet previews.
    fn generate_table(&self, diagram: &Diagram, table: &Table, options: &SqlOptions) -> String;
    /// DDL of a single foreign key.
    fn generate_reference(&self, diagram: &Diagram, reference: &Reference, options: &SqlOptions) -> String;

    /// Engine-specific model checks (in addition to the generic ones).
    fn check(&self, _diagram: &Diagram) -> Vec<Issue> {
        Vec::new()
    }
}

/// Drops the parameters the type does not accept: `text` keeps no length,
/// `varchar` keeps no scale. Unknown (user-defined) types keep everything.
pub fn fit_type_params(dt: &mut crate::model::DataType, dialect: &dyn Dialect) {
    match dialect.type_info(&dt.name).map(|t| t.params) {
        Some(TypeParams::None) => {
            dt.length = None;
            dt.scale = None;
        }
        Some(TypeParams::Length) | Some(TypeParams::Precision) => dt.scale = None,
        Some(TypeParams::PrecisionScale) | None => {}
    }
}

#[cfg(test)]
mod fit_tests {
    use super::*;
    use crate::model::DataType;

    #[test]
    fn fit_params() {
        let pg = get("postgresql");
        let mut dt = DataType::with_length("text", 255);
        fit_type_params(&mut dt, pg);
        assert_eq!(dt.length, None);
        let mut dt = DataType::with_precision("varchar", 20, 2);
        fit_type_params(&mut dt, pg);
        assert_eq!((dt.length, dt.scale), (Some(20), None));
        let mut dt = DataType::with_precision("my_domain", 5, 1);
        fit_type_params(&mut dt, pg);
        assert_eq!((dt.length, dt.scale), (Some(5), Some(1)));
    }
}
