# AGENTS.md

Guidance for coding agents working on CodeAtlas, a native Rust desktop app (egui/eframe) that statically analyzes one JavaScript, Python or C++ file and shows it as an interactive 2D or 3D graph and as one page per function.

Read `PROJECT_STATUS.md` first, then only the files your task needs. `docs/OVERVIEW.md` says what each file does; `CLAUDE.md` is the full specification.

## Commands

```sh
cargo run --release
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test                      # or one suite: cargo test --test graph_tests
```

CI runs formatting, clippy, tests and a release build on Linux and Windows. All must pass.

## Layout

| Path | Contents |
| --- | --- |
| `src/analyzer/` | Tree-sitter parsing, functions, call resolution, data flow |
| `src/models/` | Plain analysis results |
| `src/graph/` | `petgraph` model, builder, layout, renderer |
| `src/services/` | File loading and settings |
| `src/editor/`, `src/ui/`, `src/app.rs` | Source view, panels, application state |
| `tests/` | Integration tests and JavaScript, Python and C++ fixtures |

`analyzer`, `models`, `graph` and `services` form the library (`src/lib.rs`); the interface modules belong to the binary.

## Rules

- Never execute analyzed source code.
- Never invent a relationship. If it cannot be established, mark it partial or unresolved.
- The application is Rust only. JavaScript, Python and C++ are input data.
- Keep the analyzer and graph model independent of the interface.
- Analyze once per opened file, never per frame.
- Walk syntax trees iteratively: deeply nested input must not overflow the stack. `TreeCursor::depth` is linear, so track depth yourself.
- Every text the user sees goes through `tr` or `trf!` with its English and Spanish versions.
- Add no dependency without a clear technical reason.
- A change in analysis behavior needs a test. Compiling is not verification; for interface changes, run the app.
- Code, comments and the README are in English. Keep `docs/OVERVIEW.md` and `docs/OVERVIEW.es.md` in step when files change.
- Update `PROJECT_STATUS.md` when behavior or limitations change. Do not claim anything untested.

## Releases

Set the version in `Cargo.toml`, write `docs/releases/vX.Y.Z.md`, then push the tag `vX.Y.Z`. `.github/workflows/release.yml` builds and publishes the packages. Running that workflow by hand builds them without publishing.
