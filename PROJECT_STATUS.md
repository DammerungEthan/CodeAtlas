# Project status

**Current phase:** Phase 6 (Integration) complete.

## Completed
- Phase 1: Cargo project, module skeleton, dark-theme window.
- File loading with native dialog; errors for missing, non-regular, unreadable and non-UTF-8 files.
- Tree-sitter extraction of functions, parameters and source locations; syntax error reporting.
- Highlighted source view with navigation; node inspector; syntax error list.
- Scope-aware resolution of direct calls; `petgraph` graph with function, method, entry point and external nodes.
- Return expression summaries, parameter usage lines, data-flow and return edges.
- Interactive graph: layered layout, pan, zoom, drag, selection highlight, fit/reset, edge filters.

## Pending
- Phase 7 (see `CLAUDE.md` §13).
- Dependencies still to add: `serde` (only if needed).
- README completion and Windows build instructions (phase 7).

## Known limitations
- Columns are counted in bytes, not characters.
- `.jsx`/TypeScript are not supported targets.
- At most 50 syntax errors are reported.
- `new` expressions and functions passed as callbacks do not create call edges.
- Methods are resolved only through `this`, an object literal or a class name (static), always as partial. Inheritance, `super` and instances are not followed.
- Dynamic callees (`table[key]()`, `make().run()`) are recorded but not drawn.
- With any syntax error in the file, no call is marked resolved.
- Data flow does not follow transformed values (`a() + 1`, `x.items`, object or array literals, spread), object properties, or undeclared globals.
- Data flow ignores loops and branches: a later write in the same function never reaches an earlier use.
- Files over 1 MiB, and everything after a line over 2000 characters, are not highlighted.
- At most 32 origins are reported per consumed value.
- Loading and analysis run on the UI thread; very large files will stall the window.
- Windows build not verified.

## Known bugs
- None known.

## Verification (2026-12-31, Linux, Rust 1.101.0)
- `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo build`: passed.
- `cargo test`: 31 tests passed (9 parser/loader, 10 graph and layout, 7 data flow, 3 renderer geometry, 2 highlighting).
- Manual: opened `tests/fixtures/demo.js`; dragged, zoomed and selected nodes; used inspector links; opened an invalid file.

## Next task
Phase 7: release checks, Windows verification, documentation.
