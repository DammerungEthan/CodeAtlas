# CodeAtlas: the project and its files

[Versión en español](OVERVIEW.es.md)

## What it is

CodeAtlas is a desktop application written in Rust that helps you understand a JavaScript, Python or C++ file. It reads the file and draws a graph: each function is a node, and the lines show who calls whom, which values move between functions and what each one returns.

The analysis is **static**: the code is read, never executed.

## How it works

```text
.js, .py or .cpp file
   │  services/file_loader   reads the text
   ▼
analyzer/                    builds the syntax tree and extracts
   │                         functions, calls and data flow
   ▼
graph/builder                turns the results into a graph
   ▼
graph/layout + renderer      places and draws the nodes
   ▼
app.rs + ui/ + editor/       window, source code and inspector
```

A file is analyzed once, when opened. Each frame only draws.

Example:

```js
const data = getData();
const result = calculate(data);
display(result);
```

CodeAtlas sees three calls, that the result of `getData` reaches `calculate` through `data`, and that the result of `calculate` reaches `display` through `result`.

## Concepts

| Concept | Meaning |
| --- | --- |
| Node | A function, a method, the top-level code or an external callee |
| Call (blue) | One function calls another |
| Data flow (orange) | A value moves from one function to another |
| Return (green) | A result goes back to the caller and is used |
| `resolved` | Direct evidence in the code |
| `partial` | Likely, but could differ at run time |
| `unresolved` | External or unknowable |

The main rule is never to invent connections: when in doubt, a relationship is marked partial or unresolved.

## Files

### Root

| File | Purpose |
| --- | --- |
| `Cargo.toml` | Project name, version and dependencies |
| `Cargo.lock` | Exact dependency versions, for repeatable builds |
| `README.md` | Introduction, installation and limitations |
| `LICENSE` | Apache 2.0 license |
| `NOTICE` | Credits that redistributions must keep |
| `CLAUDE.md` | Project specification |
| `AGENTS.md` | Short guide for coding agents |
| `CONTRIBUTING.md`, `docs/CONTRIBUTING.es.md` | Guide for contributors, with or without AI |
| `PROJECT_STATUS.md` | Current state, limitations and verification |
| `.gitignore` | Files git does not track |
| `.gitattributes` | Same line endings on Linux and Windows |
| `.github/workflows/ci.yml` | Builds and tests on Linux and Windows with GitHub Actions |
| `.github/workflows/release.yml` | On a `v*` tag, builds the binaries and publishes the release |
| `packaging/linux/build-appimage.sh` | Packages the binary as an AppImage |
| `packaging/linux/codeatlas.desktop` | Application menu entry |
| `packaging/linux/codeatlas.svg` | Icon |

### `src/`: startup and state

| File | Purpose |
| --- | --- |
| `main.rs` | Entry point: creates the window |
| `lib.rs` | Exposes the analyzer, graph, models and services |
| `i18n.rs` | Interface language (English and Spanish) |
| `app.rs` | Application state, panel layout, file opening and navigation |

### `src/analyzer/`: code analysis

| File | Purpose |
| --- | --- |
| `mod.rs` | Defines what the module offers |
| `parser.rs` | Runs Tree-sitter, walks the tree and records syntax errors |
| `frontend.rs` | What each language provides to the shared analysis |
| `functions.rs` | Recognizes functions and methods; gets name and parameters |
| `calls.rs` | Tracks scopes and decides which function each call refers to |
| `calls/follow.rs` | Variables holding functions, built objects and inheritance |
| `calls/javascript.rs` | JavaScript scopes and calls |
| `python.rs` | Python functions and parameters |
| `calls/python.rs` | Python scopes and calls |
| `cpp.rs` | C++ functions, declarators and parameters |
| `calls/cpp.rs` | C++ scopes, declarations and calls |
| `data_flow.rs` | Follows values through variables and parameters; summarizes `return` |
| `source_location.rs` | Line and column of an element |

### `src/models/`: data types

| File | Purpose |
| --- | --- |
| `mod.rs` | Gathers the types |
| `function_info.rs` | What is known about a function: kind, parameters, returns |
| `relationship.rs` | Calls, value flows and confidence level |

### `src/graph/`: the graph

| File | Purpose |
| --- | --- |
| `mod.rs` | Defines what the module offers |
| `model.rs` | Node and edge types, on top of `petgraph` |
| `builder.rs` | Builds the graph from the analysis |
| `layout.rs` | Places nodes in columns, from callers to callees |
| `renderer.rs` | Draws the graph; handles zoom, dragging and selection |
| `renderer/space.rs` | Draws the graph in perspective |
| `space.rs` | 3D layout and camera |
| `neighborhood.rs` | Direct neighbors of a node |
| `impact.rs` | Everything that can reach a node through calls |
| `path.rs` | Shortest chain of calls between two functions |
| `value.rs` | Where a parameter or a result travels |
| `order.rs` | Reading order of the functions |
| `trail.rs` | What the graph highlights as an answer |

### `src/services/`: system access

| File | Purpose |
| --- | --- |
| `mod.rs` | Declares the services |
| `file_loader.rs` | Reads the file and explains failures (missing, not UTF-8, etc.) |
| `recent.rs` | The list of recent files |
| `background.rs` | Runs the analysis on another thread |
| `settings.rs` | Saves and reads the settings |

### `src/editor/`: source view

| File | Purpose |
| --- | --- |
| `mod.rs` | Declares the module |
| `syntax.rs` | Syntax highlighting with `syntect` |
| `source_view.rs` | Lists the code, marks lines and scrolls to them |

### `src/ui/`: interface

| File | Purpose |
| --- | --- |
| `mod.rs` | Declares the panels |
| `toolbar.rs` | Top bar: open, reload, view mode, graph controls, node search and filters |
| `zoom.rs` | Per-panel - and + buttons |
| `sidebar.rs` | Left panel with the source |
| `graph_panel.rs` | Central panel: graph and syntax warnings |
| `inspector.rs` | Bottom panel with details of the selected node |
| `ask.rs` | Path, followed value and reading order panels |
| `function_view.rs` | List, gallery and page of each function |
| `theme.rs` | Dark theme |
| `about.rs` | About window |
| `welcome.rs` | Welcome screen |
| `settings.rs` | Settings window |

### `tests/`

| File | Purpose |
| --- | --- |
| `python_tests.rs` | Python analysis |
| `cpp_tests.rs` | C++ analysis |
| `fixtures/example.cpp` | C++ example |
| `parser_tests.rs` | Functions, parameters, locations and file loading |
| `ask_tests.rs` | Why a link is not resolved, impact, paths, followed values and reading order |
| `follow_tests.rs` | When a variable or a base class is followed, and when not |
| `graph_tests.rs` | Calls, scoping and graph layout |
| `data_flow_tests.rs` | Data flow and returns |
| `accuracy_tests.rs` | Precision and recall on the annotated programs in `corpus/` |
| `robustness_tests.rs` | Damaged input: nothing may crash |
| `fixtures/example.py` | Python example |
| `fixtures/functions.js` | Every supported way of declaring a function |
| `fixtures/calls.js` | Small example of calls and data |
| `fixtures/demo.js` | Fuller example for trying the interface |
| `fixtures/invalid.js` | Code with a syntax error |
| `fixtures/empty.js` | Empty file |
| `fixtures/bom.js` | File with a byte order mark |
| `fixtures/invalid_utf8.js` | File that is not UTF-8 |

### `examples/`

| File | Purpose |
| --- | --- |
| `library.js` | Sample program to try the app with |

### `docs/`

| File | Purpose |
| --- | --- |
| `GUIDE.md`, `GUIDE.es.md` | How to use the app and read what it shows |
| `OVERVIEW.md` | This document |
| `OVERVIEW.es.md` | The same, in Spanish |
| `VISUALIZATION.md`, `VISUALIZATION.es.md` | Analysis and design of the views |
| `images/*.png` | Screenshots used in the README |
| `releases/v0.1.0.md` | Release notes for 0.1.0 |
| `releases/v0.1.1.md` | Release notes for 0.1.1 |
| `releases/v0.2.0.md` | Release notes for 0.2.0 |
| `releases/v0.2.1.md` | Release notes for 0.2.1 |
| `releases/v0.2.2.md` | Release notes for 0.2.2 |
| `releases/v0.3.0.md` | Release notes for 0.3.0 |

## Technologies

| Library | Used for |
| --- | --- |
| `eframe` / `egui` | Window and interface |
| `tree-sitter` and its JavaScript, Python and C++ grammars | Syntax parsing |
| `petgraph` | Graph structure |
| `syntect` | Syntax highlighting |
| `rfd` | Open file dialog |

Limitations are listed in the [README](../README.md#known-limitations).
