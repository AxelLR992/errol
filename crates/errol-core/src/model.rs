//! The diagram model. Everything here is serialised to the `*.errol.json` file format.
//!
//! The model is *physical*: a [`Reference`] is exactly one FOREIGN KEY constraint,
//! a [`Key`] is exactly one PRIMARY KEY / UNIQUE constraint, and so on.
//! Visual-only information (positions, colors, shapes) lives next to it but never
//! influences generated SQL.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use uuid::Uuid;

use crate::geom::{Point, Rect};

/// Current version of the JSON file format. Bump it and add a migration in `io.rs`
/// whenever a breaking change to the format is made.
pub const FORMAT_VERSION: u32 = 1;

pub type Id = Uuid;

pub fn new_id() -> Id {
    Uuid::new_v4()
}

/// sRGB color with alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Color(pub [u8; 4]);

impl Color {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Color([r, g, b, 255])
    }
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Color([r, g, b, a])
    }
    pub const WHITE: Color = Color::rgb(255, 255, 255);
    pub const BLACK: Color = Color::rgb(0, 0, 0);
    pub const TRANSPARENT: Color = Color::rgba(0, 0, 0, 0);

    pub fn r(self) -> u8 {
        self.0[0]
    }
    pub fn g(self) -> u8 {
        self.0[1]
    }
    pub fn b(self) -> u8 {
        self.0[2]
    }
    pub fn a(self) -> u8 {
        self.0[3]
    }

    /// Mix this color towards `other` by `t` (0 = self, 1 = other).
    pub fn mix(self, other: Color, t: f32) -> Color {
        let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round().clamp(0.0, 255.0) as u8;
        Color([
            m(self.r(), other.r()),
            m(self.g(), other.g()),
            m(self.b(), other.b()),
            m(self.a(), other.a()),
        ])
    }

    /// Perceived luminance in 0..1.
    pub fn luminance(self) -> f32 {
        (0.299 * self.r() as f32 + 0.587 * self.g() as f32 + 0.114 * self.b() as f32) / 255.0
    }

    /// Black or white, whichever reads best on top of this color.
    pub fn contrasting_text(self) -> Color {
        if self.luminance() > 0.6 {
            Color::rgb(20, 20, 20)
        } else {
            Color::WHITE
        }
    }

    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r(), self.g(), self.b())
    }
}

/// Palette offered in the UI for quick table coloring.
pub const TABLE_PALETTE: &[Color] = &[
    Color::rgb(0x4a, 0x7f, 0xc1), // blue (default)
    Color::rgb(0x3d, 0x9a, 0x6a), // green
    Color::rgb(0xd0, 0x8a, 0x2e), // orange
    Color::rgb(0xc0, 0x4a, 0x4a), // red
    Color::rgb(0x8a, 0x5c, 0xb8), // purple
    Color::rgb(0x2f, 0x9c, 0xa6), // teal
    Color::rgb(0x7a, 0x7a, 0x7a), // gray
    Color::rgb(0xb8, 0x9b, 0x2a), // olive
];

// ---------------------------------------------------------------------------
// Diagram
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Diagram {
    pub format_version: u32,
    pub name: String,
    #[serde(default)]
    pub comment: String,
    /// Id of the target DBMS dialect (see `dialect::registry`), e.g. `"postgresql"`.
    pub dbms: String,
    #[serde(default)]
    pub tables: Vec<Table>,
    #[serde(default)]
    pub references: Vec<Reference>,
    #[serde(default)]
    pub shapes: Vec<Shape>,
    #[serde(default)]
    pub display: DisplayOptions,
}

impl Default for Diagram {
    fn default() -> Self {
        Diagram {
            format_version: FORMAT_VERSION,
            name: "New diagram".into(),
            comment: String::new(),
            dbms: crate::dialect::DEFAULT_DIALECT.into(),
            tables: Vec::new(),
            references: Vec::new(),
            shapes: Vec::new(),
            display: DisplayOptions::default(),
        }
    }
}

/// What to show inside table symbols (like PowerDesigner's "Display Preferences").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DisplayOptions {
    pub show_data_types: bool,
    pub show_key_flags: bool,
    pub show_not_null: bool,
    pub show_schema: bool,
    pub show_reference_names: bool,
    pub show_cardinality: bool,
    /// Route reference lines with horizontal/vertical segments.
    pub orthogonal_references: bool,
    pub show_grid: bool,
    pub snap_to_grid: bool,
    pub grid_size: f32,
}

impl Default for DisplayOptions {
    fn default() -> Self {
        DisplayOptions {
            show_data_types: true,
            show_key_flags: true,
            show_not_null: false,
            show_schema: true,
            show_reference_names: true,
            show_cardinality: false,
            orthogonal_references: true,
            show_grid: true,
            snap_to_grid: true,
            grid_size: 10.0,
        }
    }
}

impl Diagram {
    pub fn table(&self, id: Id) -> Option<&Table> {
        self.tables.iter().find(|t| t.id == id)
    }
    pub fn table_mut(&mut self, id: Id) -> Option<&mut Table> {
        self.tables.iter_mut().find(|t| t.id == id)
    }
    pub fn reference(&self, id: Id) -> Option<&Reference> {
        self.references.iter().find(|r| r.id == id)
    }
    pub fn reference_mut(&mut self, id: Id) -> Option<&mut Reference> {
        self.references.iter_mut().find(|r| r.id == id)
    }
    pub fn shape(&self, id: Id) -> Option<&Shape> {
        self.shapes.iter().find(|s| s.id == id)
    }
    pub fn shape_mut(&mut self, id: Id) -> Option<&mut Shape> {
        self.shapes.iter_mut().find(|s| s.id == id)
    }

    /// Kind of object with this id, if any.
    pub fn kind_of(&self, id: Id) -> Option<ObjectKind> {
        if self.table(id).is_some() {
            Some(ObjectKind::Table)
        } else if self.reference(id).is_some() {
            Some(ObjectKind::Reference)
        } else if self.shape(id).is_some() {
            Some(ObjectKind::Shape)
        } else {
            None
        }
    }

    /// A table name not used yet, of the form `<base>_<n>`.
    pub fn unique_table_name(&self, base: &str) -> String {
        (1..)
            .map(|n| format!("{base}_{n}"))
            .find(|n| !self.tables.iter().any(|t| t.name.eq_ignore_ascii_case(n)))
            .unwrap()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ObjectKind {
    Table,
    Reference,
    Shape,
}

// ---------------------------------------------------------------------------
// Tables
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Table {
    pub id: Id,
    pub name: String,
    /// Schema the table belongs to. Empty means "the default schema" of the DBMS.
    #[serde(default)]
    pub schema: String,
    #[serde(default)]
    pub comment: String,
    /// Top-left corner of the symbol in diagram coordinates.
    pub position: Point,
    /// Header/accent color of the symbol.
    pub color: Color,
    #[serde(default)]
    pub columns: Vec<Column>,
    #[serde(default)]
    pub primary_key: Option<Key>,
    /// UNIQUE constraints (PowerDesigner's "alternate keys").
    #[serde(default)]
    pub unique_keys: Vec<Key>,
    #[serde(default)]
    pub indexes: Vec<Index>,
    #[serde(default)]
    pub checks: Vec<CheckConstraint>,
    /// DBMS-specific options, keyed by `"<dialect>.<option>"`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, String>,
}

impl Table {
    pub fn new(name: impl Into<String>, position: Point) -> Self {
        Table {
            id: new_id(),
            name: name.into(),
            schema: String::new(),
            comment: String::new(),
            position,
            color: TABLE_PALETTE[0],
            columns: Vec::new(),
            primary_key: None,
            unique_keys: Vec::new(),
            indexes: Vec::new(),
            checks: Vec::new(),
            extra: BTreeMap::new(),
        }
    }

    pub fn column(&self, id: Id) -> Option<&Column> {
        self.columns.iter().find(|c| c.id == id)
    }
    pub fn column_mut(&mut self, id: Id) -> Option<&mut Column> {
        self.columns.iter_mut().find(|c| c.id == id)
    }
    pub fn column_by_name(&self, name: &str) -> Option<&Column> {
        self.columns.iter().find(|c| c.name.eq_ignore_ascii_case(name))
    }

    pub fn is_pk_column(&self, col: Id) -> bool {
        self.primary_key.as_ref().is_some_and(|k| k.columns.contains(&col))
    }
    pub fn is_unique_column(&self, col: Id) -> bool {
        self.unique_keys.iter().any(|k| k.columns.contains(&col))
    }

    /// Ordered list of PK column ids (empty when there is no PK).
    pub fn pk_columns(&self) -> Vec<Id> {
        self.primary_key.as_ref().map(|k| k.columns.clone()).unwrap_or_default()
    }

    /// Adds/removes a column from the primary key, creating or dropping the
    /// constraint as needed. PK columns are always mandatory.
    pub fn set_pk_column(&mut self, col: Id, in_pk: bool) {
        if in_pk {
            let name = format!("pk_{}", self.name);
            let pk = self.primary_key.get_or_insert_with(|| Key::new(name));
            if !pk.columns.contains(&col) {
                pk.columns.push(col);
            }
            if let Some(c) = self.column_mut(col) {
                c.mandatory = true;
            }
        } else if let Some(pk) = &mut self.primary_key {
            pk.columns.retain(|c| *c != col);
            if pk.columns.is_empty() {
                self.primary_key = None;
            }
        }
    }

    /// Qualified display name, `schema.name` when a schema is set.
    pub fn qualified_name(&self) -> String {
        if self.schema.is_empty() {
            self.name.clone()
        } else {
            format!("{}.{}", self.schema, self.name)
        }
    }

    /// Removes a column and every reference to it inside this table
    /// (keys, indexes). Empty keys/indexes are dropped.
    pub fn remove_column(&mut self, col: Id) {
        self.columns.retain(|c| c.id != col);
        if let Some(pk) = &mut self.primary_key {
            pk.columns.retain(|c| *c != col);
            if pk.columns.is_empty() {
                self.primary_key = None;
            }
        }
        for k in &mut self.unique_keys {
            k.columns.retain(|c| *c != col);
        }
        self.unique_keys.retain(|k| !k.columns.is_empty());
        for i in &mut self.indexes {
            i.columns.retain(|c| c.column != Some(col));
        }
        self.indexes.retain(|i| !i.columns.is_empty());
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Column {
    pub id: Id,
    pub name: String,
    pub data_type: DataType,
    /// `NOT NULL` (PowerDesigner's "Mandatory").
    #[serde(default)]
    pub mandatory: bool,
    /// Default value expression, written verbatim into SQL.
    #[serde(default)]
    pub default: Option<String>,
    #[serde(default)]
    pub identity: Option<Identity>,
    #[serde(default)]
    pub comment: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, String>,
}

impl Column {
    pub fn new(name: impl Into<String>, data_type: DataType) -> Self {
        Column {
            id: new_id(),
            name: name.into(),
            data_type,
            mandatory: false,
            default: None,
            identity: None,
            comment: String::new(),
            extra: BTreeMap::new(),
        }
    }
}

/// A column data type. `name` is the DBMS type name (as listed by the dialect,
/// or any user-defined type name such as an enum).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataType {
    pub name: String,
    /// Length (varchar/char/bit) or precision (numeric/time/timestamp).
    #[serde(default)]
    pub length: Option<u32>,
    /// Scale (numeric).
    #[serde(default)]
    pub scale: Option<u32>,
    /// Array type (`integer[]`).
    #[serde(default)]
    pub array: bool,
}

impl DataType {
    pub fn simple(name: impl Into<String>) -> Self {
        DataType { name: name.into(), length: None, scale: None, array: false }
    }
    pub fn with_length(name: impl Into<String>, length: u32) -> Self {
        DataType { name: name.into(), length: Some(length), scale: None, array: false }
    }
    pub fn with_precision(name: impl Into<String>, precision: u32, scale: u32) -> Self {
        DataType { name: name.into(), length: Some(precision), scale: Some(scale), array: false }
    }
}

impl std::fmt::Display for DataType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.name)?;
        match (self.length, self.scale) {
            (Some(l), Some(s)) => write!(f, "({l},{s})")?,
            (Some(l), None) => write!(f, "({l})")?,
            _ => {}
        }
        if self.array {
            write!(f, "[]")?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Identity {
    /// `GENERATED ALWAYS AS IDENTITY`
    Always,
    /// `GENERATED BY DEFAULT AS IDENTITY`
    ByDefault,
}

/// PRIMARY KEY or UNIQUE constraint.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Key {
    pub id: Id,
    /// Constraint name. Empty lets the database pick one.
    pub name: String,
    pub columns: Vec<Id>,
}

impl Key {
    pub fn new(name: impl Into<String>) -> Self {
        Key { id: new_id(), name: name.into(), columns: Vec::new() }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CheckConstraint {
    pub id: Id,
    pub name: String,
    pub expression: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Index {
    pub id: Id,
    pub name: String,
    #[serde(default)]
    pub unique: bool,
    /// Access method (`btree`, `hash`, `gin`…). Empty = DBMS default.
    #[serde(default)]
    pub method: String,
    pub columns: Vec<IndexColumn>,
    /// Predicate for partial indexes (`WHERE …`), written verbatim.
    #[serde(default)]
    pub predicate: Option<String>,
    /// Columns added with `INCLUDE (…)` (covering index).
    #[serde(default)]
    pub include: Vec<Id>,
}

impl Index {
    pub fn new(name: impl Into<String>) -> Self {
        Index {
            id: new_id(),
            name: name.into(),
            unique: false,
            method: String::new(),
            columns: Vec::new(),
            predicate: None,
            include: Vec::new(),
        }
    }
}

/// One index element: a column or an expression.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IndexColumn {
    #[serde(default)]
    pub column: Option<Id>,
    /// Used when `column` is `None`, e.g. `lower(email)`.
    #[serde(default)]
    pub expression: Option<String>,
    #[serde(default)]
    pub descending: bool,
}

impl IndexColumn {
    pub fn column(id: Id) -> Self {
        IndexColumn { column: Some(id), expression: None, descending: false }
    }
}

// ---------------------------------------------------------------------------
// References (foreign keys)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RefAction {
    #[default]
    NoAction,
    Restrict,
    Cascade,
    SetNull,
    SetDefault,
}

impl RefAction {
    pub const ALL: [RefAction; 5] =
        [RefAction::NoAction, RefAction::Restrict, RefAction::Cascade, RefAction::SetNull, RefAction::SetDefault];

    pub fn label(self) -> &'static str {
        match self {
            RefAction::NoAction => "No action",
            RefAction::Restrict => "Restrict",
            RefAction::Cascade => "Cascade",
            RefAction::SetNull => "Set null",
            RefAction::SetDefault => "Set default",
        }
    }
}

/// A FOREIGN KEY constraint: `child(child_cols) REFERENCES parent(parent_cols)`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reference {
    pub id: Id,
    /// Constraint name.
    pub name: String,
    #[serde(default)]
    pub comment: String,
    /// The referenced table.
    pub parent: Id,
    /// The referencing table (holds the FK columns).
    pub child: Id,
    #[serde(default)]
    pub joins: Vec<Join>,
    #[serde(default)]
    pub on_delete: RefAction,
    #[serde(default)]
    pub on_update: RefAction,
    #[serde(default)]
    pub deferrable: bool,
    /// Intermediate points of the line, in diagram coordinates (user routed).
    #[serde(default)]
    pub waypoints: Vec<Point>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Join {
    pub parent_column: Id,
    pub child_column: Id,
}

/// Cardinality derived from the physical definition of a reference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cardinality {
    /// Every child row must reference a parent (FK columns NOT NULL).
    pub mandatory: bool,
    /// At most one child per parent (FK columns are unique / are the PK).
    pub one_to_one: bool,
}

impl Cardinality {
    /// Label on the parent side.
    pub fn parent_label(self) -> &'static str {
        if self.mandatory {
            "1..1"
        } else {
            "0..1"
        }
    }
    /// Label on the child side.
    pub fn child_label(self) -> &'static str {
        if self.one_to_one {
            "0..1"
        } else {
            "0..*"
        }
    }
}

impl Reference {
    pub fn cardinality(&self, diagram: &Diagram) -> Cardinality {
        let Some(child) = diagram.table(self.child) else {
            return Cardinality { mandatory: false, one_to_one: false };
        };
        let fk: Vec<Id> = self.joins.iter().map(|j| j.child_column).collect();
        let mandatory = !fk.is_empty()
            && fk.iter().all(|c| child.column(*c).is_some_and(|c| c.mandatory));
        let same_set = |cols: &[Id]| !cols.is_empty() && cols.len() == fk.len() && cols.iter().all(|c| fk.contains(c));
        let one_to_one = child.primary_key.as_ref().is_some_and(|k| same_set(&k.columns))
            || child.unique_keys.iter().any(|k| same_set(&k.columns));
        Cardinality { mandatory, one_to_one }
    }
}

// ---------------------------------------------------------------------------
// Shapes (decoration only)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShapeKind {
    Rectangle,
    RoundedRectangle,
    Ellipse,
    /// Text note (folded-corner rectangle).
    Note,
    /// Free text without border.
    Text,
}

impl ShapeKind {
    pub fn label(self) -> &'static str {
        match self {
            ShapeKind::Rectangle => "Rectangle",
            ShapeKind::RoundedRectangle => "Rounded rectangle",
            ShapeKind::Ellipse => "Ellipse",
            ShapeKind::Note => "Note",
            ShapeKind::Text => "Text",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Shape {
    pub id: Id,
    pub kind: ShapeKind,
    pub rect: Rect,
    pub fill: Color,
    pub stroke: Color,
    #[serde(default = "default_stroke_width")]
    pub stroke_width: f32,
    #[serde(default)]
    pub text: String,
    #[serde(default = "default_text_color")]
    pub text_color: Color,
    #[serde(default = "default_font_size")]
    pub font_size: f32,
}

fn default_stroke_width() -> f32 {
    1.0
}
fn default_text_color() -> Color {
    Color::rgb(30, 30, 30)
}
fn default_font_size() -> f32 {
    12.0
}

impl Shape {
    pub fn new(kind: ShapeKind, rect: Rect) -> Self {
        let (fill, stroke) = match kind {
            ShapeKind::Note => (Color::rgb(0xff, 0xf6, 0xc8), Color::rgb(0xb8, 0xa2, 0x4a)),
            ShapeKind::Text => (Color::TRANSPARENT, Color::TRANSPARENT),
            _ => (Color::rgba(0xe8, 0xee, 0xf7, 0xff), Color::rgb(0x7a, 0x8b, 0xa6)),
        };
        Shape {
            id: new_id(),
            kind,
            rect,
            fill,
            stroke,
            stroke_width: 1.0,
            text: match kind {
                ShapeKind::Note | ShapeKind::Text => "Text".into(),
                _ => String::new(),
            },
            text_color: default_text_color(),
            font_size: 12.0,
        }
    }
}
