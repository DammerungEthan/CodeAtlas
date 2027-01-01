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
- A language plugs in through `analyzer::frontend::Frontend`; shared code does not check which language it is reading.
- Resolution changes must keep `tests/accuracy_tests.rs` passing; add the case to `tests/corpus/`.
- A change in analysis behavior needs a test. Compiling is not verification; for interface changes, run the app.
- Code, comments and the README are in English. Keep `docs/OVERVIEW.md` and `docs/OVERVIEW.es.md` in step when files change.
- Update `PROJECT_STATUS.md` when behavior or limitations change. Do not claim anything untested.

## Releases

Set the version in `Cargo.toml`, write `docs/releases/vX.Y.Z.md`, then push the tag `vX.Y.Z`. `.github/workflows/release.yml` builds and publishes the packages. Running that workflow by hand builds them without publishing.

## Roadmap

Analysis written for 0.3.0. These are proposals: start a phase only when asked, one at a time, and record progress in `PROJECT_STATUS.md`.

### Where the app stands

| Strength | Gap |
| --- | --- |
| Three languages, static only, confidence on every relationship | The user sees *that* a link is partial, not *why* |
| 2D, 3D and per-function views | They show the graph; they do not answer questions about it |
| Honest limitations, tests on Linux and Windows | Accuracy is not measured: tests cover chosen cases |
| Fast on ordinary files | Analysis runs on the interface thread (about 0.66 s to open 2000 functions; the busiest page takes about 48 ms per frame) |
| One file, read carefully | Real questions cross files |

Technical debt: `analyzer/calls.rs` and `calls/cpp.rs` (about 2400 lines together) keep the state of every language in one `Collector` and branch on `Language`; `CLAUDE.md` still describes a JavaScript-only app in several sections.

The idea that should guide new work: **move from drawing the code to answering questions about it, and always show the evidence.**

Sizes are relative: S, M, L.

### Phase 8: Solid ground

- (M) Analyze in a background thread, with progress and cancel.
- (M) One trait per language (scopes, bindings, resolution) behind a shared collector. Move C++ and Python state out of `Collector`. No behavior change.
- (M) Accuracy corpus: small annotated programs per language with the expected edges; report precision and recall in CI. A resolved edge that is wrong fails the build.
- (S) Fuzz the analyzers with arbitrary and truncated input.
- (S) Bring `CLAUDE.md` up to date.

Done when: opening a large file never freezes the window, and a number says how accurate each language is.

### Phase 9: Ask the graph

- (S) **Why?** Each edge explains its confidence ("virtual method called through a reference", "name reassigned on line 12") and marks the evidence lines. Store the reason next to `Confidence`.
- (M) **Impact:** select a function and see everything that can reach it, by distance, with the uncertain part kept apart.
- (M) **Path:** choose two functions and see how one reaches the other.
- (M) **Follow a value:** start at a parameter or result and light up only where it travels.
- (S) **Reading order:** a guided tour from entry points, leaves first or callers first.

Done when: "what breaks if I change this?" takes one click.

### Phase 10: See change

- (M) **Structural diff** on reload and against the last git commit: functions and calls added, removed or rewired, drawn on the graph. Read git objects; run nothing from the repository.
- (M) Stable layout: unchanged functions stay where they were.
- (M) History slider over the commits that touched the file.
- (S) Notes pinned to functions, kept in a sidecar file and matched by name and shape.

Done when: a review can start from what changed in the structure instead of from the text diff.

### Phase 11: The whole project

- (L) Open a folder: resolve imports, `from` imports and includes across files, with the same confidence rules.
- (M) Semantic zoom: folders, then files, then functions, with calls added up at each level.
- (M) Give 3D a meaning: a code city where files are districts and height is size or fan-in. Remove the view if it does not help.
- (M) Findings, each with its evidence: cycles, hubs, functions nothing here calls (say "no caller found", never "dead").
- (M) Cache per file by content, so only what changed is analyzed.

Done when: a project of a few hundred files can be explored without reading it first.

### Phase 12: Out of the window

- (S) Export the view as SVG or PNG, and the graph as Mermaid, DOT or JSON (`serde`).
- (M) Command line without a window: analyze, export, and compare two versions. Lets CI comment "this change adds a cycle".
- (M) **Static against real:** import a coverage or profile file the user already has and paint what ran over what is written. CodeAtlas still executes nothing.
- (S) Compact text map of a selection, to paste into a review or a coding assistant. Local file or clipboard only.

Done when: what CodeAtlas knows can be used without opening it.

### Phase 13: Reach

- (M each) TypeScript, then Rust or Go, on the Phase 8 trait.
- (M) Accessibility: keyboard navigation of the graph, colorblind-safe palette, line styles that do not rely on color.
- (S) Move the texts to one table per language, so a third language is one file.
- (M) Signed releases; manual Windows and other-distribution testing.

### Suggested order

Phase 8, then "Why?" and "Impact" from Phase 9, then the diff from Phase 10. They are the cheapest way to make the tool clearly more useful than a call graph, and Phases 11 and 12 build on them.
