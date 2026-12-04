# AGENTS.md

Guidance for AI coding agents working on this repository. Human contributors may find it
useful too; the process rules come from [CONTRIBUTING.md](CONTRIBUTING.md).

## Project

**Errol** is a desktop editor for physical data model diagrams, in the style of
PowerDesigner's PDM diagrams, written in Rust with `egui`/`eframe` 0.38. Scope rules:

* Only physical diagrams. A reference is exactly one foreign key: this is not an
  entity-relationship tool, and nothing in the model is conceptual or logical.
* Colors, shapes and positions are presentation only. They must never change the
  generated SQL.
* PostgreSQL (latest, currently 18) is the only engine, but everything engine-specific
  goes through the `Dialect` trait so that others can be added.
* Mouse-first editing, like PowerDesigner.

## Layout

```
crates/errol-core   library, no GUI dependency, unit tested
  model.rs          diagram model (serde); the file format and FORMAT_VERSION
  ops.rs            editing operations (FK column migration, deletes, paste…)
  naming.rs         generated names (singular FK column names)
  revert.rs         "Cancel" for property windows
  dialect/          Dialect trait + registry; postgres.rs
  route.rs          orthogonal reference routing and manual-route dragging
  scene.rs          table layout and the display list shared by canvas and exports
  export/           svg.rs, png.rs
  check.rs          Check Model
  io.rs             JSON load/save and format migrations
  tests/sample.rs   end-to-end test; writes examples/ on request
crates/errol        the desktop app (binary `errol`)
  app.rs            menus, toolbar, panels, shortcuts, files, undo commits
  canvas.rs         drawing and mouse interaction
  dialogs/          property windows and the SQL dialog
  welcome.rs        welcome screen; recent.rs: recent-files list
examples/           sample diagram and its exports (generated)
```

## Commands

```sh
cargo build --workspace
cargo test --workspace
cargo clippy --workspace --all-targets        # must report no warnings
ERROL_WRITE_EXAMPLE=1 cargo test -p errol-core --test sample   # regenerate examples/
cargo run -p errol -- examples/ecommerce.errol.json
```

There is no `rustfmt.toml` yet and the code is not formatted with rustfmt's defaults:
**do not run `cargo fmt` on the whole tree**. Match the style of the surrounding code
(lines up to about 120 characters).

## Conventions

* **Keep logic in `errol-core`** and test it there. The app crate should only translate
  user input into calls to `ops`, `dialect` and friends, and draw the result.
* **One display list.** The canvas and the SVG/PNG exports both draw `scene::build`. A
  drawing change goes into `scene.rs`, so exports keep matching the screen.
* **Engine-specific behavior** (types, quoting, DDL, checks) goes into a `Dialect`
  implementation, never into generic code. New SQL options go into `SqlOptions`.
* **File format.** Changing the serialized model means bumping `FORMAT_VERSION` in
  `model.rs` and adding a migration in `io.rs`, so older files keep opening. Lists keep their order, so
  that saved files diff cleanly.
* **Undo** is snapshot-based: the app commits a history step whenever no gesture is in
  progress and no text field has focus. Edits mutate `Diagram` directly; there is no
  command pattern to extend.
* **Keyboard shortcuts** must not fire while a text field is focused: check
  `ctx.text_edit_focused()`, not widget focus (the canvas itself is focusable).
* **egui 0.38 API:** `App::ui`, `egui::Panel::top/bottom/left`,
  `CentralPanel::no_frame()`, `MenuBar::new().ui`, `ui.close()`,
  `egui::Id::unique` (not `Id::new`). Inside a `Grid`, use `util::sized_text` for text
  fields of a fixed width.
* If the app state changes after the canvas was painted (menus, dialogs, shortcuts),
  request a repaint, or the window shows a stale frame until the next input.

## Testing the GUI

Unit tests cover the core. To check a UI change, run the app and look at it. On Linux
with Wayland, launch it under XWayland so that `xdotool` and `import` can drive and capture
only its window:

```sh
XDG_CONFIG_HOME=/tmp/errol-test env -u WAYLAND_DISPLAY target/debug/errol &
W=$(xdotool search --onlyvisible --name "^Errol" | tail -1)
import -window "$W" screenshot.png
```

* Set `XDG_CONFIG_HOME` to a scratch folder so the user's recent-files list is untouched.
* egui drops instant clicks: move the pointer there first, then press and hold the button
  about 100 ms (`xdotool mousedown 1; sleep 0.12; xdotool mouseup 1`).
* Stop the app with `pkill -x errol`. Do not use `pkill -f` (it matches its own shell) or
  `xdotool windowclose` (it bypasses the unsaved-changes prompt).
* The window opens on the user's desktop: say so before launching it.

## Git and changes

* Follow [CONTRIBUTING.md](CONTRIBUTING.md): GitFlow, gitmoji commit messages, Semantic
  Versioning and Keep a Changelog.
* Do not commit, push or open pull requests unless asked. Never commit directly to `main`
  or `develop`: work on a `feature/…` or `bugfix/…` branch created from `develop`, and
  open pull requests against `develop`.
* Add an entry under `## [Unreleased]` in `CHANGELOG.md` for every user-visible change.
* Regenerate `examples/` when the drawing or the SQL output changes, and update the README
  when features or shortcuts change.
* Before reporting work as done: tests pass, clippy is clean, and UI changes were looked at
  in the running app.
