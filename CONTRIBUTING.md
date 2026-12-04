# Contributing to Errol

Thanks for helping! This document describes how work flows into the project. In short:

* **Branching:** [GitFlow](#branching-gitflow). Every pull request starts from `develop`
  and targets `develop`.
* **Commit messages:** [gitmoji](#commit-messages-gitmoji).
* **Versions:** [Semantic Versioning](#versioning-semantic-versioning).
* **Changelog:** [Keep a Changelog](#changelog-keep-a-changelog).

## Development setup

You need a recent stable Rust toolchain.

```sh
cargo run -p errol                    # run the app (add --release for a fast build)
cargo test --workspace                # all tests
cargo clippy --workspace --all-targets
```

See the [README](README.md) for the architecture and [AGENTS.md](AGENTS.md) for the
project conventions in more detail.

## Branching (GitFlow)

The project follows [GitFlow](https://nvie.com/posts/a-successful-git-branching-model/):

| Branch | Purpose |
|---|---|
| `main` | Released versions only. Every commit on `main` is a release, tagged `vX.Y.Z`. |
| `develop` | Integration branch: the next release in progress. |
| `feature/<short-name>` | New features and most other work. Branched from `develop`. |
| `bugfix/<short-name>` | Fixes for unreleased code. Branched from `develop`. |
| `release/X.Y.Z` | Release preparation (version bump, changelog). Branched from `develop`. |
| `hotfix/X.Y.Z` | Urgent fixes to a released version. Branched from `main`. |

### Pull requests

**Every pull request is created from `develop` and targets `develop`.**

1. Update `develop`, then create your branch from it:
   `git switch develop && git pull && git switch -c feature/my-change`.
2. Commit your work (see the commit rules below) and update the changelog.
3. Open the pull request against `develop`. Keep it focused on one change.

No pull request targets `main`. Maintainers update `main` only when they finish a release or
a hotfix (`git flow release finish` / `git flow hotfix finish`), which also merges the
changes back into `develop` and creates the version tag.

Before opening a pull request, check that:

- [ ] `cargo test --workspace` passes.
- [ ] `cargo clippy --workspace --all-targets` reports no warnings.
- [ ] `CHANGELOG.md` has an entry under `[Unreleased]` for user-visible changes.
- [ ] The example files are regenerated if the drawing or the SQL output changed
      (`ERROL_WRITE_EXAMPLE=1 cargo test -p errol-core --test sample`).

## Commit messages (gitmoji)

Commit messages start with a [gitmoji](https://gitmoji.dev) that tells what kind of change
the commit is, followed by a short summary in the imperative mood:

```
<gitmoji> <Summary, imperative, at most 72 characters>

<Optional body: what changed and why, wrapped at 72 characters.>
```

Use the emoji character itself (`✨`), not its `:code:`. One gitmoji per commit: if a
commit needs two, it probably wants to be two commits. The most common ones:

| Gitmoji | Use for |
|---|---|
| ✨ | A new feature |
| 🐛 | A bug fix |
| 🚑️ | A critical hotfix |
| 💄 | UI and style changes |
| ♻️ | Refactoring without a behavior change |
| ⚡️ | Performance |
| ✅ | Adding or updating tests |
| 📝 | Documentation |
| 🚚 | Moving or renaming files |
| 🔥 | Removing code or files |
| 🔧 | Configuration files |
| ⬆️ | Upgrading dependencies |
| 🗃️ | Changes to the diagram file format |
| 💥 | A breaking change |
| 🔖 | A release or version tag |

Examples:

```
✨ Generate SQL for the selected tables and references
🐛 Clear the length when a type without parameters is typed
📝 Document the GitFlow branching model
```

## Versioning (Semantic Versioning)

Errol follows [Semantic Versioning 2.0.0](https://semver.org): `MAJOR.MINOR.PATCH`.

* **MAJOR**: incompatible changes. For Errol, the main ones are diagram files that older
  versions can no longer open, or removed features.
* **MINOR**: new features that keep compatibility.
* **PATCH**: bug fixes only.

While the version is `0.y.z` the project is in initial development, and a minor version
may contain breaking changes.

The diagram file format has its own `format_version` (`FORMAT_VERSION` in
`crates/errol-core/src/model.rs`). A change to the format bumps it and adds a migration in
`io.rs`, so that older files keep opening.

The version lives in the workspace `Cargo.toml` (`[workspace.package] version`) and is
bumped on the `release/X.Y.Z` or `hotfix/X.Y.Z` branch.

## Changelog (Keep a Changelog)

`CHANGELOG.md` follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/).

* Every pull request with a user-visible change adds an entry under `## [Unreleased]`, in
  one of these sections: `Added`, `Changed`, `Deprecated`, `Removed`, `Fixed`, `Security`.
* Write entries for users, not for developers: what changed for them, not how the code
  changed. Internal refactors and tests usually need no entry.
* When a release is prepared, `[Unreleased]` becomes `## [X.Y.Z] - YYYY-MM-DD` and a new
  empty `[Unreleased]` section is started.
