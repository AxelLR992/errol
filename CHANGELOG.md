# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0] - 2026-12-04

### Added

- Installers: a Windows setup program (all users) and portable zip, and a Linux AppImage,
  `.deb` and tarball, built by GitHub Actions when a version tag is pushed.
- Application icon, shown in the window, the Windows executable and Linux menus.
- Desktop editor for physical data model diagrams, in the style of PowerDesigner's PDM
  diagrams, written in Rust with `egui`.
- Tables with columns (data type, length/precision, scale, arrays, NOT NULL, default,
  identity, comment), schema, comment and color.
- Primary keys, unique keys and check constraints.
- Indexes: unique, access method, descending and expression elements, `INCLUDE` columns
  and partial-index `WHERE`.
- References that map one to one to foreign keys. Creating one migrates the parent key
  columns into the child table, named after the singular parent table (`rigs.id` →
  `wells.rig_id`). ON DELETE / ON UPDATE actions and DEFERRABLE are editable.
- Cardinality derived from the physical model: nullable foreign keys are drawn dashed,
  unique foreign keys make a reference one-to-one. Cardinality labels can be shown from
  the View menu.
- Reference lines routed orthogonally around tables. Segments can be dragged to route a
  line by hand, and *Reset route* returns it to automatic routing.
- Decorative shapes (rectangle, rounded rectangle, ellipse, note, text) that never affect
  the schema.
- Export to SVG, PNG (1×, 2×, 3×) and a SQL script, with DROP / CREATE SCHEMA /
  IF NOT EXISTS / comments / indexes / foreign keys / quoting / transaction options.
- SQL generation for a selection: select tables and references, right-click and choose
  *Generate SQL…*.
- Check Model (F4) for naming, key, type and PostgreSQL-specific problems.
- PostgreSQL 18+ support, behind a `Dialect` trait so that other engines can be added.
- Property windows that edit live, with OK and Cancel. Cancel reverts only the changes made
  in that window.
- Column reordering by drag and drop, in the Columns tab and with Alt+drag on the diagram.
- Welcome screen to create a diagram, open a recent one or pick a file, plus
  *File ▸ Open recent*, *File ▸ Close* and opening files dropped onto the window.
- Undo/redo, copy/paste (also between windows), duplicate, align, z-order, browser panel,
  grid with snapping, zoom and pan.
- JSON file format (`*.errol.json`) with a `format_version` field and migrations.

### Changed

- The project is named Errol. Diagram files use the `.errol.json` extension; files saved
  with the earlier `.pdd.json` extension still open. The recent-files list moved from the
  `pdd` to the `errol` settings folder and is carried over automatically.

[Unreleased]: https://github.com/AxelLR992/errol/compare/v0.1.0...develop
[0.1.0]: https://github.com/AxelLR992/errol/releases/tag/v0.1.0
