# Physical Data Diagrams (PDD): plan

A Rust desktop application that works like PowerDesigner's Physical Data Model diagrams,
and only those diagrams.

## 1. Key decisions

| Topic | Decision | Why |
|---|---|---|
| GUI toolkit | `eframe`/`egui` (native, wgpu/glow) | Pure Rust and cross-platform (Linux/Windows/macOS). Custom canvas drawing is straightforward and there are no web dependencies. |
| File dialogs | `rfd` | Native open/save dialogs. |
| Storage format | JSON (`*.pdd.json`) with a `format_version` field | Human readable, diffable in git, native `serde` support, and easy to migrate. Elements are kept in `Vec`s, so their order is stable and diffs stay clean. |
| IDs | UUID v4 per object | Stable references between objects (columns ↔ keys ↔ FKs) that survive renames. |
| Rendering | A single **scene/display-list** built in the core (`Vec<Prim>`) | The canvas and the SVG/PNG export draw the same primitives, so exports look exactly like the screen. |
| Text metrics | Monospace font (Hack) with a fixed advance (0.6 em) | The core can lay out text without a GUI. The SVG export embeds a matching font stack, and the PNG export loads Hack explicitly. |
| PNG export | SVG → `resvg` raster | One rendering path. |
| Undo/redo | Snapshot history (the whole `Diagram` is cloned) | Simple and bulletproof for diagrams of a few hundred tables. A snapshot is committed when no drag or text edit is in progress. |
| DB engines | `Dialect` trait plus a registry, with PostgreSQL (18+) as the first implementation | Data types, identifier rules, index methods, DDL generation and dialect checks all sit behind the trait. A new engine is a new module plus one registry line. |

## 2. Workspace layout

```
crates/
  pdd-core/        # no GUI dependency: model, dialects, scene, exports, checks, tests
    model.rs       # Diagram, Table, Column, Key, Index, Reference, Shape, styles
    ops.rs         # editing operations (create reference with FK-column migration, delete cascade…)
    dialect/       # Dialect trait, registry, postgres.rs
    scene.rs       # table layout + display list primitives
    export/        # svg.rs, png.rs, (sql via dialect)
    check.rs       # "Check Model" (like PowerDesigner)
    io.rs          # load/save JSON + format migration
  pdd-app/         # eframe desktop application
    app.rs         # menus, shortcuts, file handling, panels
    canvas.rs      # pan/zoom, tools, hit testing, selection, dragging, resizing
    dialogs/       # table / reference / shape property sheets, SQL preview, check results
    history.rs     # undo/redo
examples/          # sample diagrams
```

## 3. Model (physical, not ER)

* **Table**: name, schema, comment, position, color; **columns** (name, data type with
  length/precision/scale/array, mandatory = NOT NULL, default, identity ALWAYS/BY DEFAULT, comment);
  **primary key** (named, multi-column); **unique keys** (alternate keys, `<ak>`); **indexes**
  (name, columns with ASC/DESC, unique, method, `WHERE` predicate for partial indexes).
* **Reference**: exactly one physical FOREIGN KEY constraint. It holds the child (referencing)
  table, the parent (referenced) table, the column joins (parent col ↔ child col), ON DELETE and
  ON UPDATE. Cardinality is *derived* from the physical facts: nullable FK columns mean 0..1, and
  unique FK columns mean one-to-one.
* **Shape**: rectangle, rounded rectangle, ellipse and text note, each with fill, stroke and
  text. Shapes are purely visual and never appear in SQL.

## 4. UI (PowerDesigner-like)

* Menu bar (File / Edit / View / Database / Help) and a **toolbox** (Pointer, Table, Reference,
  Rectangle, Rounded, Ellipse, Note). A tool stays active until you right-click or press Esc,
  as in PowerDesigner.
* **Canvas**: grid with snapping, wheel to scroll, Ctrl+wheel to zoom, middle-drag or
  space-drag to pan, click/Shift-click/rubber-band selection, drag to move, handles to resize
  shapes, Delete, Ctrl+A, Ctrl+D duplicate, and copy/paste.
* **Reference tool**: drag from the child table to the parent table. The parent's PK columns
  are migrated into the child as FK columns (an existing same-named column is reused).
* Double-click opens the **property sheet**: General / Columns / Keys / Indexes / Preview (SQL)
  tabs for tables, General / Joins / Integrity / Preview for references, and a style sheet for shapes.
* **Browser** panel listing tables, references and shapes; click to select or locate.
* **Database ▸ Generate SQL** (preview, options, save), **Database ▸ Check Model** (results
  panel that links to the objects), **File ▸ Export SVG / PNG / SQL**.
* Table symbols like PowerDesigner: header with the name, rows `name  type  <pk,fk,ak>`, and
  optionally `not null`. Reference lines have an arrow at the parent, an optional constraint
  label and optional cardinality.

## 5. Milestones

1. Core model + JSON I/O + Postgres dialect + SQL generation + unit tests.
2. Scene layout + SVG/PNG export + tests.
3. App shell: menus, file handling, canvas with pan/zoom/grid, rendering of the scene.
4. Tools: create tables, references, shapes; select, move, resize, delete; undo/redo.
5. Property sheets (tables, references, shapes), browser, colors.
6. SQL preview/generation dialog, Check Model, export dialogs, unsaved-changes guard.
7. Sample diagram, README, polish.

## 6. Adding another database engine later

1. Create `crates/pdd-core/src/dialect/<engine>.rs` implementing `Dialect`.
2. Register it in `dialect::registry()`.
3. The UI picks the type list, index methods and DDL from the diagram's `dbms` field, so
   nothing else changes. Per-engine extras go in `Column::extra`/`Table::extra` maps, which the
   model already has.
