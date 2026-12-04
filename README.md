# Errol

A desktop editor for **physical data model diagrams**, in the style of PowerDesigner's
PDM diagrams. Written in Rust with `egui`. Named after Errol, the keeper of records at the
historical society in *Fields of Mistria*.

![Example](examples/ecommerce.png)

## Install

Download the latest build from the [Releases](../../releases) page.

* **Windows:** `Errol-X.Y.Z-setup.exe` installs for all users (needs administrator rights),
  or unzip `errol-X.Y.Z-windows-x64.zip` and run `errol.exe`. The installers are not
  signed yet, so SmartScreen shows "Windows protected your PC": choose *More info* ▸
  *Run anyway*. The installer also adds Errol to the *Open with* list for `.json` files.
* **Linux:** `Errol-X.Y.Z-x86_64.AppImage` (make it executable and run it),
  `errol_X.Y.Z_amd64.deb` (`sudo apt install ./errol_X.Y.Z_amd64.deb`), or the
  `errol-X.Y.Z-linux-x64.tar.gz` archive.

Check downloads against `SHA256SUMS`. Installers are built by the
[release workflow](.github/workflows/release.yml); the packaging files live in `packaging/`.

## Run

```sh
cargo run --release -p errol                                      # welcome screen
cargo run --release -p errol -- examples/ecommerce.errol.json     # open a file
cargo test --workspace
```

## Features

* **Tables**: columns (type, length/precision, scale, arrays, NOT NULL, default, identity,
  comment), primary key, unique keys (`<ak>`), check constraints, schema, comment and color.
* **References**: one reference is exactly one `FOREIGN KEY`. Drag from the **child** table
  to the **parent** table with the Reference tool, and the parent key columns are migrated
  into the child, named after the singular parent (`rigs.id` → `wells.rig_id`; an existing
  matching column is reused). Deleting the last FK column of a reference deletes it.
  Joins, ON DELETE/UPDATE and DEFERRABLE are editable. Cardinality is derived from the
  physical model: nullable FK columns draw a dashed line, and unique FK columns make the
  reference one-to-one.
* **Reference lines** are routed orthogonally around tables automatically. Drag any segment
  to route a line by hand. The segment moves perpendicular to itself and the ends stay
  attached when tables move. Use *Reset route* (context menu or Format menu) to go back to
  automatic routing.
* **Indexes**: unique, access method (btree, hash, gin, gist, spgist, brin), DESC elements,
  expression elements, `INCLUDE` columns and partial-index `WHERE`.
* **Shapes**: rectangle, rounded rectangle, ellipse, note and text, with colors. Shapes are
  decoration only and never appear in SQL.
* **Export**: SVG, PNG (1×/2×/3×) and a SQL script (Database ▸ Generate database, Ctrl+G),
  with DROP / IF NOT EXISTS / quoting / transaction options. To script only part of the
  diagram, select tables and references, right-click and choose *Generate SQL…*.
* **Check model** (F4): duplicate names, missing PK, FK type mismatches, FKs to non-unique
  columns, Postgres identifier length, reserved words, identity/precision rules and more.
  Click a result to jump to the object.
* Property sheets that edit live, with OK and Cancel (Cancel reverts only what that sheet
  changed) and a SQL **Preview** tab, undo/redo, copy/paste (also between windows),
  duplicate, align, z-order, browser panel, grid with snapping, zoom/pan, and orthogonal or
  straight reference lines.

The welcome screen, shown at startup and after *File ▸ Close* (`Ctrl+W`), creates a new
diagram, reopens a recent one or opens a file. Diagram files can also be dropped onto the
window.

### Mouse and keyboard

| Action | How |
|---|---|
| Create a table / reference | `T` / `R`, or the toolbox. Tools stay active until right-click or `Esc`. |
| Edit an object | Double-click it (double-click empty space for diagram properties) or press `Enter`. |
| Select | Click, Shift/Ctrl+click, or rubber band on empty space |
| Pan / zoom | Wheel, middle-drag or Space+drag / Ctrl+wheel, `Ctrl+0` fit, `Ctrl+1` 100 % |
| Edit | `Ctrl+Z`/`Ctrl+Y`, `Ctrl+C`/`X`/`V`, `Ctrl+D`, `Del`, arrows to nudge |
| Reorder columns | Alt+drag a column inside a table, or drag ☰ in the Columns tab |

## File format

Diagrams are pretty-printed JSON (`*.errol.json`; files from before the rename, `*.pdd.json`,
open as well) with a `format_version` field. Objects are
referenced by UUID, so renames never break links, and lists keep their order, so diffs
stay readable in git. Older format versions are upgraded in `errol-core/src/io.rs`.

## Architecture

```
crates/errol-core   no GUI dependency; fully unit tested
  model.rs        diagram model (serde)
  ops.rs          editing operations (FK column migration, delete cascade, paste…)
  dialect/        Dialect trait + registry; postgres.rs (PostgreSQL 18+)
  route.rs        orthogonal router (avoids tables) and manual-route dragging
  scene.rs        table layout, GUI-independent display list, route cache
  export/         svg.rs (from the display list), png.rs (resvg)
  check.rs        Check Model
  io.rs           JSON load/save + format migration
crates/errol    eframe/egui desktop application (canvas, dialogs, undo, files)
```

The canvas and the SVG/PNG exporters draw the **same display list** (`scene::build`), so
exports match the screen.

### Adding a database engine

1. Implement `errol_core::dialect::Dialect` in `crates/errol-core/src/dialect/<engine>.rs`. It
   covers the type catalogue, identifier quoting and limits, index methods, FK type
   compatibility, DDL generation and engine-specific checks.
2. Add it to `dialect::registry()`.

The DBMS is selected per diagram (Diagram properties). The UI takes data types, index
methods and SQL from the selected dialect. Engine-specific options can go in the
`extra` maps on tables and columns.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md): the project uses GitFlow (pull requests go from
`develop` to `develop`), gitmoji commit messages, Semantic Versioning and
[Keep a Changelog](CHANGELOG.md). Coding agents: see [AGENTS.md](AGENTS.md).
