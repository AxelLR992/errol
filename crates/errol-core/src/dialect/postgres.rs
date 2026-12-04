//! PostgreSQL (18+) dialect.

use std::fmt::Write as _;

use super::{Dialect, SqlOptions, TypeCategory as C, TypeInfo, TypeParams as P};
use crate::check::{Issue, Severity};
use crate::model::{DataType, Diagram, Identity, Index, RefAction, Reference, Table};

pub struct PostgreSql;

const fn t(name: &'static str, category: C, params: P, aliases: &'static [&'static str]) -> TypeInfo {
    TypeInfo { name, category, params, aliases, identity_capable: false }
}
const fn ti(name: &'static str, aliases: &'static [&'static str]) -> TypeInfo {
    TypeInfo { name, category: C::Numeric, params: P::None, aliases, identity_capable: true }
}

static TYPES: &[TypeInfo] = &[
    // Numeric
    ti("smallint", &["int2"]),
    ti("integer", &["int", "int4"]),
    ti("bigint", &["int8"]),
    t("numeric", C::Numeric, P::PrecisionScale, &["decimal"]),
    t("real", C::Numeric, P::None, &["float4"]),
    t("double precision", C::Numeric, P::None, &["float8", "float"]),
    t("smallserial", C::Numeric, P::None, &["serial2"]),
    t("serial", C::Numeric, P::None, &["serial4"]),
    t("bigserial", C::Numeric, P::None, &["serial8"]),
    t("money", C::Numeric, P::None, &[]),
    // Character
    t("varchar", C::Character, P::Length, &["character varying"]),
    t("char", C::Character, P::Length, &["character", "bpchar"]),
    t("text", C::Character, P::None, &[]),
    t("citext", C::Character, P::None, &[]),
    // Binary
    t("bytea", C::Binary, P::None, &[]),
    // Date / time
    t("date", C::DateTime, P::None, &[]),
    t("time", C::DateTime, P::Precision, &["time without time zone"]),
    t("timetz", C::DateTime, P::Precision, &["time with time zone"]),
    t("timestamp", C::DateTime, P::Precision, &["timestamp without time zone"]),
    t("timestamptz", C::DateTime, P::Precision, &["timestamp with time zone"]),
    t("interval", C::DateTime, P::Precision, &[]),
    // Boolean
    t("boolean", C::Boolean, P::None, &["bool"]),
    // UUID
    t("uuid", C::Uuid, P::None, &[]),
    // JSON / XML
    t("jsonb", C::Json, P::None, &[]),
    t("json", C::Json, P::None, &[]),
    t("xml", C::Json, P::None, &[]),
    // Network
    t("inet", C::Network, P::None, &[]),
    t("cidr", C::Network, P::None, &[]),
    t("macaddr", C::Network, P::None, &[]),
    t("macaddr8", C::Network, P::None, &[]),
    // Geometric
    t("point", C::Geometric, P::None, &[]),
    t("line", C::Geometric, P::None, &[]),
    t("lseg", C::Geometric, P::None, &[]),
    t("box", C::Geometric, P::None, &[]),
    t("path", C::Geometric, P::None, &[]),
    t("polygon", C::Geometric, P::None, &[]),
    t("circle", C::Geometric, P::None, &[]),
    // Text search
    t("tsvector", C::TextSearch, P::None, &[]),
    t("tsquery", C::TextSearch, P::None, &[]),
    // Bit strings
    t("bit", C::BitString, P::Length, &[]),
    t("varbit", C::BitString, P::Length, &["bit varying"]),
    // Ranges and multiranges
    t("int4range", C::Range, P::None, &[]),
    t("int8range", C::Range, P::None, &[]),
    t("numrange", C::Range, P::None, &[]),
    t("tsrange", C::Range, P::None, &[]),
    t("tstzrange", C::Range, P::None, &[]),
    t("daterange", C::Range, P::None, &[]),
    t("int4multirange", C::Range, P::None, &[]),
    t("int8multirange", C::Range, P::None, &[]),
    t("nummultirange", C::Range, P::None, &[]),
    t("tsmultirange", C::Range, P::None, &[]),
    t("tstzmultirange", C::Range, P::None, &[]),
    t("datemultirange", C::Range, P::None, &[]),
    // Other
    t("oid", C::Other, P::None, &[]),
    t("pg_lsn", C::Other, P::None, &[]),
    t("pg_snapshot", C::Other, P::None, &[]),
];

/// Reserved key words (PostgreSQL docs, appendix C: "reserved" and
/// "reserved (can be function or type)").
static RESERVED: &[&str] = &[
    "all", "analyse", "analyze", "and", "any", "array", "as", "asc", "asymmetric", "authorization",
    "binary", "both", "case", "cast", "check", "collate", "collation", "column", "concurrently",
    "constraint", "create", "cross", "current_catalog", "current_date", "current_role",
    "current_schema", "current_time", "current_timestamp", "current_user", "default", "deferrable",
    "desc", "distinct", "do", "else", "end", "except", "false", "fetch", "for", "foreign", "freeze",
    "from", "full", "grant", "group", "having", "ilike", "in", "initially", "inner", "intersect",
    "into", "is", "isnull", "join", "lateral", "leading", "left", "like", "limit", "localtime",
    "localtimestamp", "natural", "not", "notnull", "null", "offset", "on", "only", "or", "order",
    "outer", "overlaps", "placing", "primary", "references", "returning", "right", "select",
    "session_user", "similar", "some", "symmetric", "system_user", "table", "tablesample", "then",
    "to", "trailing", "true", "union", "unique", "user", "using", "variadic", "verbose", "when",
    "where", "window", "with",
];

static INDEX_METHODS: &[&str] = &["btree", "hash", "gist", "spgist", "gin", "brin"];

fn base_type(name: &str) -> String {
    let n = name.trim().to_ascii_lowercase();
    match PostgreSql.type_info(&n) {
        Some(t) => t.name.to_string(),
        None => n,
    }
}

/// `serial` types are just integers with a sequence default.
fn serial_base(name: &str) -> Option<&'static str> {
    match name {
        "smallserial" => Some("smallint"),
        "serial" => Some("integer"),
        "bigserial" => Some("bigint"),
        _ => None,
    }
}

fn action_sql(a: RefAction) -> &'static str {
    match a {
        RefAction::NoAction => "NO ACTION",
        RefAction::Restrict => "RESTRICT",
        RefAction::Cascade => "CASCADE",
        RefAction::SetNull => "SET NULL",
        RefAction::SetDefault => "SET DEFAULT",
    }
}

fn sql_string(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

impl PostgreSql {
    fn table_ident(&self, t: &Table, o: &SqlOptions) -> String {
        if t.schema.trim().is_empty() {
            self.quote_ident(&t.name, o.quote_all)
        } else {
            format!("{}.{}", self.quote_ident(t.schema.trim(), o.quote_all), self.quote_ident(&t.name, o.quote_all))
        }
    }

    fn type_sql(&self, dt: &DataType) -> String {
        let info = self.type_info(&dt.name);
        let name = info.map(|i| i.name.to_string()).unwrap_or_else(|| dt.name.trim().to_string());
        let mut s = name;
        // Unknown (user-defined) types get whatever parameters the user typed.
        let allows_scale = matches!(info.map(|i| i.params), Some(P::PrecisionScale) | None);
        let allows_length = info.is_none_or(|i| i.params != P::None);
        match (dt.length, dt.scale) {
            (Some(l), Some(sc)) if allows_scale => {
                let _ = write!(s, "({l},{sc})");
            }
            (Some(l), _) if allows_length => {
                let _ = write!(s, "({l})");
            }
            _ => {}
        }
        if dt.array {
            s.push_str("[]");
        }
        s
    }

    fn column_list(&self, table: &Table, ids: &[crate::model::Id], o: &SqlOptions) -> String {
        ids.iter()
            .map(|id| match table.column(*id) {
                Some(c) => self.quote_ident(&c.name, o.quote_all),
                None => "/* missing column */".into(),
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn create_table(&self, table: &Table, o: &SqlOptions, out: &mut String) {
        let ine = if o.if_not_exists { "IF NOT EXISTS " } else { "" };
        let _ = writeln!(out, "CREATE TABLE {ine}{} (", self.table_ident(table, o));
        let mut lines: Vec<String> = Vec::new();
        for c in &table.columns {
            let mut l = format!("    {} {}", self.quote_ident(&c.name, o.quote_all), self.type_sql(&c.data_type));
            match c.identity {
                Some(Identity::Always) => l.push_str(" GENERATED ALWAYS AS IDENTITY"),
                Some(Identity::ByDefault) => l.push_str(" GENERATED BY DEFAULT AS IDENTITY"),
                None => {}
            }
            if let Some(d) = c.default.as_deref().map(str::trim).filter(|d| !d.is_empty()) {
                let _ = write!(l, " DEFAULT {d}");
            }
            if c.mandatory || table.is_pk_column(c.id) {
                l.push_str(" NOT NULL");
            }
            lines.push(l);
        }
        let constraint = |name: &str| {
            if name.trim().is_empty() {
                String::new()
            } else {
                format!("CONSTRAINT {} ", self.quote_ident(name.trim(), o.quote_all))
            }
        };
        if let Some(pk) = table.primary_key.as_ref().filter(|k| !k.columns.is_empty()) {
            lines.push(format!(
                "    {}PRIMARY KEY ({})",
                constraint(&pk.name),
                self.column_list(table, &pk.columns, o)
            ));
        }
        for k in table.unique_keys.iter().filter(|k| !k.columns.is_empty()) {
            lines.push(format!("    {}UNIQUE ({})", constraint(&k.name), self.column_list(table, &k.columns, o)));
        }
        for ck in table.checks.iter().filter(|c| !c.expression.trim().is_empty()) {
            lines.push(format!("    {}CHECK ({})", constraint(&ck.name), ck.expression.trim()));
        }
        out.push_str(&lines.join(",\n"));
        out.push_str("\n);\n");
    }

    fn comments(&self, table: &Table, o: &SqlOptions, out: &mut String) {
        let tname = self.table_ident(table, o);
        let mut any = false;
        if !table.comment.trim().is_empty() {
            let _ = writeln!(out, "COMMENT ON TABLE {tname} IS {};", sql_string(table.comment.trim()));
            any = true;
        }
        for c in table.columns.iter().filter(|c| !c.comment.trim().is_empty()) {
            let _ = writeln!(
                out,
                "COMMENT ON COLUMN {tname}.{} IS {};",
                self.quote_ident(&c.name, o.quote_all),
                sql_string(c.comment.trim())
            );
            any = true;
        }
        if any {
            out.push('\n');
        }
    }

    fn create_index(&self, table: &Table, idx: &Index, o: &SqlOptions, out: &mut String) {
        let elems: Vec<String> = idx
            .columns
            .iter()
            .filter_map(|ic| {
                let base = match (ic.column.and_then(|id| table.column(id)), &ic.expression) {
                    (Some(c), _) => self.quote_ident(&c.name, o.quote_all),
                    (None, Some(e)) if !e.trim().is_empty() => format!("({})", e.trim()),
                    _ => return None,
                };
                Some(if ic.descending { format!("{base} DESC") } else { base })
            })
            .collect();
        if elems.is_empty() {
            return;
        }
        let unique = if idx.unique { "UNIQUE " } else { "" };
        let ine = if o.if_not_exists { "IF NOT EXISTS " } else { "" };
        let name = if idx.name.trim().is_empty() {
            String::new()
        } else {
            format!("{} ", self.quote_ident(idx.name.trim(), o.quote_all))
        };
        let _ = write!(out, "CREATE {unique}INDEX {ine}{name}ON {}", self.table_ident(table, o));
        let method = idx.method.trim().to_ascii_lowercase();
        if !method.is_empty() && method != "btree" {
            let _ = write!(out, " USING {method}");
        }
        let _ = write!(out, " ({})", elems.join(", "));
        if !idx.include.is_empty() {
            let _ = write!(out, " INCLUDE ({})", self.column_list(table, &idx.include, o));
        }
        if let Some(p) = idx.predicate.as_deref().map(str::trim).filter(|p| !p.is_empty()) {
            let _ = write!(out, " WHERE {p}");
        }
        out.push_str(";\n");
    }

    fn foreign_key(&self, d: &Diagram, r: &Reference, o: &SqlOptions, out: &mut String) {
        let (Some(child), Some(parent)) = (d.table(r.child), d.table(r.parent)) else {
            return;
        };
        if r.joins.is_empty() {
            let _ = writeln!(out, "-- Reference {} has no join columns: skipped", r.name);
            return;
        }
        let child_cols: Vec<_> = r.joins.iter().map(|j| j.child_column).collect();
        let parent_cols: Vec<_> = r.joins.iter().map(|j| j.parent_column).collect();
        let _ = write!(out, "ALTER TABLE {} ADD ", self.table_ident(child, o));
        if !r.name.trim().is_empty() {
            let _ = write!(out, "CONSTRAINT {} ", self.quote_ident(r.name.trim(), o.quote_all));
        }
        let _ = write!(
            out,
            "FOREIGN KEY ({})\n    REFERENCES {} ({})",
            self.column_list(child, &child_cols, o),
            self.table_ident(parent, o),
            self.column_list(parent, &parent_cols, o)
        );
        if r.on_delete != RefAction::NoAction {
            let _ = write!(out, "\n    ON DELETE {}", action_sql(r.on_delete));
        }
        if r.on_update != RefAction::NoAction {
            let _ = write!(out, "\n    ON UPDATE {}", action_sql(r.on_update));
        }
        if r.deferrable {
            out.push_str("\n    DEFERRABLE INITIALLY DEFERRED");
        }
        out.push_str(";\n");
    }
}

impl Dialect for PostgreSql {
    fn id(&self) -> &'static str {
        "postgresql"
    }

    fn name(&self) -> &'static str {
        "PostgreSQL 18+"
    }

    fn data_types(&self) -> &'static [TypeInfo] {
        TYPES
    }

    fn default_column_type(&self) -> DataType {
        DataType::with_length("varchar", 255)
    }

    fn default_pk_type(&self) -> DataType {
        DataType::simple("bigint")
    }

    fn index_methods(&self) -> &'static [&'static str] {
        INDEX_METHODS
    }

    fn method_supports_unique(&self, method: &str) -> bool {
        let m = method.trim().to_ascii_lowercase();
        m.is_empty() || m == "btree"
    }

    fn default_schema(&self) -> &'static str {
        "public"
    }

    fn max_identifier_length(&self) -> usize {
        63
    }

    fn is_reserved_word(&self, word: &str) -> bool {
        RESERVED.binary_search(&word.to_ascii_lowercase().as_str()).is_ok()
    }

    fn quote_ident(&self, ident: &str, force: bool) -> String {
        let simple = ident
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_lowercase() || c == '_')
            && ident.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '$');
        if force || !simple || self.is_reserved_word(ident) {
            format!("\"{}\"", ident.replace('"', "\"\""))
        } else {
            ident.to_string()
        }
    }

    fn fk_column_type(&self, parent: &DataType) -> DataType {
        let base = base_type(&parent.name);
        let mut dt = parent.clone();
        if let Some(b) = serial_base(&base) {
            dt.name = b.to_string();
        }
        dt
    }

    fn types_compatible(&self, parent: &DataType, child: &DataType) -> bool {
        let norm = |d: &DataType| {
            let b = base_type(&d.name);
            (serial_base(&b).map(str::to_string).unwrap_or(b), d.array)
        };
        norm(parent) == norm(child)
    }

    fn generate_script(&self, d: &Diagram, o: &SqlOptions) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "-- ============================================================");
        let _ = writeln!(out, "-- Diagram : {}", d.name.replace('\n', " "));
        let _ = writeln!(out, "-- DBMS    : {}", self.name());
        let tables: Vec<&Table> = d.tables.iter().filter(|t| o.includes(t.id)).collect();
        let references: Vec<&Reference> = d.references.iter().filter(|r| o.includes(r.id)).collect();
        if o.scope.is_some() {
            let plural = |n: usize, w: &str| format!("{n} {w}{}", if n == 1 { "" } else { "s" });
            let _ = writeln!(
                out,
                "-- Scope   : selection ({}, {})",
                plural(tables.len(), "table"),
                plural(references.len(), "reference")
            );
        }
        let _ = writeln!(out, "-- ============================================================\n");
        if o.transaction {
            out.push_str("BEGIN;\n\n");
        }

        if o.drop_tables && !tables.is_empty() {
            for t in tables.iter().rev() {
                let _ = writeln!(out, "DROP TABLE IF EXISTS {} CASCADE;", self.table_ident(t, o));
            }
            out.push('\n');
        }

        if o.create_schemas {
            let mut schemas: Vec<&str> = tables
                .iter()
                .map(|t| t.schema.trim())
                .filter(|s| !s.is_empty() && *s != self.default_schema())
                .collect();
            schemas.sort_unstable();
            schemas.dedup();
            for s in &schemas {
                let _ = writeln!(out, "CREATE SCHEMA IF NOT EXISTS {};", self.quote_ident(s, o.quote_all));
            }
            if !schemas.is_empty() {
                out.push('\n');
            }
        }

        for t in &tables {
            let _ = writeln!(out, "-- Table: {}", t.qualified_name());
            self.create_table(t, o, &mut out);
            out.push('\n');
            if o.comments {
                self.comments(t, o, &mut out);
            }
            if o.indexes && !t.indexes.is_empty() {
                for i in &t.indexes {
                    self.create_index(t, i, o, &mut out);
                }
                out.push('\n');
            }
        }

        if o.foreign_keys && !references.is_empty() {
            let _ = writeln!(out, "-- Foreign keys");
            for r in &references {
                self.foreign_key(d, r, o, &mut out);
                out.push('\n');
            }
        }

        if o.transaction {
            out.push_str("COMMIT;\n");
        }
        out
    }

    fn generate_table(&self, _d: &Diagram, t: &Table, o: &SqlOptions) -> String {
        let mut out = String::new();
        self.create_table(t, o, &mut out);
        if o.comments {
            out.push('\n');
            self.comments(t, o, &mut out);
        }
        if o.indexes {
            for i in &t.indexes {
                self.create_index(t, i, o, &mut out);
            }
        }
        out
    }

    fn generate_reference(&self, d: &Diagram, r: &Reference, o: &SqlOptions) -> String {
        let mut out = String::new();
        self.foreign_key(d, r, o, &mut out);
        out
    }

    fn check(&self, d: &Diagram) -> Vec<Issue> {
        let mut issues = Vec::new();
        let max = self.max_identifier_length();
        let long = |name: &str| name.len() > max;
        for t in &d.tables {
            let tq = t.qualified_name();
            if long(&t.name) {
                issues.push(Issue::new(Severity::Error, t.id, format!("Table '{tq}': name exceeds {max} bytes")));
            }
            if self.is_reserved_word(&t.name) {
                issues.push(Issue::new(
                    Severity::Warning,
                    t.id,
                    format!("Table '{tq}': name is a reserved word and will be quoted"),
                ));
            }
            for c in &t.columns {
                if long(&c.name) {
                    issues.push(Issue::new(
                        Severity::Error,
                        t.id,
                        format!("Column '{tq}.{}': name exceeds {max} bytes", c.name),
                    ));
                }
                if self.is_reserved_word(&c.name) {
                    issues.push(Issue::new(
                        Severity::Warning,
                        t.id,
                        format!("Column '{tq}.{}': name is a reserved word and will be quoted", c.name),
                    ));
                }
                let info = self.type_info(&c.data_type.name);
                match info {
                    None => issues.push(Issue::new(
                        Severity::Warning,
                        t.id,
                        format!(
                            "Column '{tq}.{}': unknown type '{}' (assumed to be a user-defined type)",
                            c.name, c.data_type.name
                        ),
                    )),
                    Some(info) => {
                        if info.params == P::PrecisionScale && c.data_type.scale.is_some() && c.data_type.length.is_none() {
                            issues.push(Issue::new(
                                Severity::Error,
                                t.id,
                                format!("Column '{tq}.{}': a scale needs a precision", c.name),
                            ));
                        }
                        if let (Some(p), Some(s)) = (c.data_type.length, c.data_type.scale) {
                            if info.params == P::PrecisionScale && s > p {
                                issues.push(Issue::new(
                                    Severity::Error,
                                    t.id,
                                    format!("Column '{tq}.{}': scale {s} is greater than precision {p}", c.name),
                                ));
                            }
                        }
                        if info.params == P::Precision && c.data_type.length.is_some_and(|p| p > 6) {
                            issues.push(Issue::new(
                                Severity::Error,
                                t.id,
                                format!("Column '{tq}.{}': time precision must be between 0 and 6", c.name),
                            ));
                        }
                        if c.identity.is_some() && !info.identity_capable {
                            issues.push(Issue::new(
                                Severity::Error,
                                t.id,
                                format!(
                                    "Column '{tq}.{}': identity columns must be smallint, integer or bigint",
                                    c.name
                                ),
                            ));
                        }
                    }
                }
                if c.identity.is_some() && c.default.as_deref().is_some_and(|d| !d.trim().is_empty()) {
                    issues.push(Issue::new(
                        Severity::Error,
                        t.id,
                        format!("Column '{tq}.{}': an identity column cannot have a default value", c.name),
                    ));
                }
            }
            for i in &t.indexes {
                let m = i.method.trim().to_ascii_lowercase();
                if !m.is_empty() && !INDEX_METHODS.contains(&m.as_str()) {
                    issues.push(Issue::new(
                        Severity::Warning,
                        t.id,
                        format!("Index '{}' on '{tq}': unknown access method '{m}'", i.name),
                    ));
                }
                if i.unique && !self.method_supports_unique(&m) {
                    issues.push(Issue::new(
                        Severity::Error,
                        t.id,
                        format!("Index '{}' on '{tq}': access method '{m}' does not support UNIQUE", i.name),
                    ));
                }
                if long(&i.name) {
                    issues.push(Issue::new(Severity::Error, t.id, format!("Index '{}': name exceeds {max} bytes", i.name)));
                }
            }
        }
        for r in &d.references {
            if long(&r.name) {
                issues.push(Issue::new(Severity::Error, r.id, format!("Reference '{}': name exceeds {max} bytes", r.name)));
            }
        }
        issues
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reserved_list_is_sorted() {
        let mut v = RESERVED.to_vec();
        v.sort_unstable();
        assert_eq!(v, RESERVED);
    }

    #[test]
    fn quoting() {
        let p = PostgreSql;
        assert_eq!(p.quote_ident("customer_id", false), "customer_id");
        assert_eq!(p.quote_ident("Customer", false), "\"Customer\"");
        assert_eq!(p.quote_ident("order", false), "\"order\"");
        assert_eq!(p.quote_ident("a b", false), "\"a b\"");
        assert_eq!(p.quote_ident("x", true), "\"x\"");
    }

    #[test]
    fn type_rendering() {
        let p = PostgreSql;
        assert_eq!(p.type_sql(&DataType::with_length("varchar", 50)), "varchar(50)");
        assert_eq!(p.type_sql(&DataType::with_precision("numeric", 10, 2)), "numeric(10,2)");
        assert_eq!(p.type_sql(&DataType::with_length("timestamptz", 3)), "timestamptz(3)");
        assert_eq!(p.type_sql(&DataType::with_length("integer", 3)), "integer");
        let mut arr = DataType::simple("text");
        arr.array = true;
        assert_eq!(p.type_sql(&arr), "text[]");
        assert_eq!(p.type_sql(&DataType::simple("my_enum")), "my_enum");
    }

    #[test]
    fn serial_fk_type() {
        let p = PostgreSql;
        assert_eq!(p.fk_column_type(&DataType::simple("bigserial")).name, "bigint");
        assert!(p.types_compatible(&DataType::simple("serial"), &DataType::simple("int4")));
        assert!(!p.types_compatible(&DataType::simple("bigint"), &DataType::simple("integer")));
    }
}
