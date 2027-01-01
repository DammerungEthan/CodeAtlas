# Project status

**Current phase:** Phase 3 (Call graph) complete.

## Completed
- Phase 1: Cargo project, module skeleton, dark-theme window.
- File loading with native dialog; errors for missing, non-regular, unreadable and non-UTF-8 files.
- Tree-sitter extraction of functions, parameters and source locations; syntax error reporting.
- Plain source view with line numbers and a temporary textual list of functions and calls.
- Scope-aware resolution of direct calls; `petgraph` graph with function, method, entry point and external nodes.

## Pending
- Phases 4–7 (see `CLAUDE.md` §13).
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
- Loading and analysis run on the UI thread; very large files will stall the window.
- Windows build not verified.

## Known bugs
- None known.

## Verification (2026-12-31, Linux, Rust 1.101.0)
- `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo build`: passed.
- `cargo test`: 17 tests passed (8 parser/loader, 9 call graph).
- Manual: opened `tests/fixtures/calls.js` through the dialog.

## Next task
Phase 4: return expressions, simple assignments and data-flow edges, with tests.
