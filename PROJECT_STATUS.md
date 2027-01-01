# Project status

**Current phase:** Phase 4 (Data flow) complete.

## Completed
- Phase 1: Cargo project, module skeleton, dark-theme window.
- File loading with native dialog; errors for missing, non-regular, unreadable and non-UTF-8 files.
- Tree-sitter extraction of functions, parameters and source locations; syntax error reporting.
- Plain source view with line numbers and a temporary textual list of functions and calls.
- Scope-aware resolution of direct calls; `petgraph` graph with function, method, entry point and external nodes.
- Return expression summaries, parameter usage lines, data-flow and return edges.

## Pending
- Phases 5–7 (see `CLAUDE.md` §13).
- Dependencies still to add: `syntect` (phase 6), `serde` (only if needed).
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
- At most 32 origins are reported per consumed value.
- Loading and analysis run on the UI thread; very large files will stall the window.
- Windows build not verified.

## Known bugs
- None known.

## Verification (2026-12-31, Linux, Rust 1.101.0)
- `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo build`: passed.
- `cargo test`: 24 tests passed (8 parser/loader, 9 call graph, 7 data flow).
- Manual: opened `tests/fixtures/calls.js` through the dialog.

## Next task
Phase 5: custom `egui::Painter` graph view (layout, pan, zoom, selection, dragging, edge styles).
