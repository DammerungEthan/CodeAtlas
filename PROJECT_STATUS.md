# Project status

**Current phase:** Phase 2 (JavaScript parser) complete.

## Completed
- Phase 1: Cargo project, module skeleton, dark-theme window.
- File loading with native dialog; errors for missing, non-regular, unreadable and non-UTF-8 files.
- Tree-sitter extraction of functions, parameters and source locations; syntax error reporting.
- Plain source view with line numbers and a temporary function list (central panel).

## Pending
- Phases 3–7 (see `CLAUDE.md` §13).
- Dependencies still to add: `petgraph` (phase 3), `syntect` (phase 6), `serde` (only if needed).
- README completion and Windows build instructions (phase 7).

## Known limitations
- Columns are counted in bytes, not characters.
- `.jsx`/TypeScript are not supported targets.
- At most 50 syntax errors are reported.
- Loading and analysis run on the UI thread; very large files will stall the window.
- Windows build not verified.

## Known bugs
- None known.

## Verification (2026-12-31, Linux, Rust 1.101.0)
- `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo build`: passed.
- `cargo test`: 8 parser/loader tests passed.
- Manual: opened `tests/fixtures/functions.js` through the dialog.

## Next task
Phase 3: detect direct calls, resolve local ones, build the `petgraph` call graph, with tests.
