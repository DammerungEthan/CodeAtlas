# Project status

**Current phase:** Phase 7 (Release) complete. Version 0.1.1.

## Completed
- File loading with native dialog and error messages.
- JavaScript and Python parsing, function extraction, calls and limited data flow.
- Tree-sitter extraction of functions, parameters, returns, source locations and syntax errors.
- Scope-aware call resolution and limited data-flow analysis.
- `petgraph` graph with an interactive `egui` view: layout, pan, zoom, drag, selection, fit/reset, filters.
- Highlighted source view with navigation and node inspector.
- README, project guides in English and Spanish (`docs/`), MIT license, CI.
- Releases with Linux AppImage and archive (glibc 2.28+) and Windows zip.

## Pending
- Manual interface test on Windows.
- Release binaries are unsigned.
- AppImage tried only on Debian 13; other distributions are untested.

## Known limitations
See the README. Additional implementation limits:
- Python dynamic dispatch, decorators, inheritance and advanced binding patterns are only partially analyzed.
- Columns are counted in bytes.
- At most 50 syntax errors and 32 origins per consumed value are reported.
- Files over 1 MiB, and everything after a line over 2000 characters, are not highlighted.
- `serde` from the planned stack is not used: nothing is serialized.

## Known bugs
- None known.

## Verification (2027-01-01, Rust 1.101.0)
- Linux (local): `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked` (55 tests).
- Linux and Windows: GitHub Actions on the pull request that added Python.
- Manual (Linux): the JavaScript interface, as released in 0.1.1. Opening Python files in the interface is not yet released.

## Next task
Try CodeAtlas on real JavaScript files and record wrong or missing relationships.
