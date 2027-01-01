# CodeAtlas

A native desktop application, written in Rust, that turns a JavaScript file into an interactive graph of its functions, calls and data flow. The analysis is purely static: the analyzed code is never executed.

A file-by-file guide to the project is available in [English](docs/OVERVIEW.md) and [Spanish](docs/OVERVIEW.es.md).

![CodeAtlas with a function selected: highlighted source, graph and inspector](docs/screenshot.png)

## Features

- Open a JavaScript file and read it with syntax highlighting and line numbers.
- Graph of functions, methods, top-level code and external callees.
- Separate colors for calls, data flow and returned values; dashed lines for relationships that are not fully resolved.
- Pan, zoom, drag nodes, fit to screen, reset the view and filter by edge type.
- Select a node to highlight its neighbors and source, and to inspect parameters, returns and incoming and outgoing relationships.
- Jump from any entry in the inspector to its source line.
- Syntax errors are listed; the rest of the file is still analyzed.

## Installation

Download a Linux or Windows x86_64 build from the [releases page](https://github.com/DammerungEthan/CodeAtlas/releases), or build from source as follows. On Linux the AppImage runs on distributions with glibc 2.28 or newer: make it executable with `chmod +x` and run it.

Requirements: a stable Rust toolchain ([rustup](https://rustup.rs)) and a C compiler for the Tree-sitter grammar.

### Linux

On Debian or Ubuntu, `build-essential` provides the compiler. The file dialog uses the XDG desktop portal.

```sh
cargo build --release
./target/release/codeatlas
```

### Windows

Install the *Desktop development with C++* workload of the Visual Studio Build Tools, then in PowerShell:

```powershell
cargo build --release
.\target\release\codeatlas.exe
```

## Usage

1. Click **Open file…** and choose a `.js`, `.mjs` or `.cjs` file.
2. Drag the background to pan, scroll to zoom, drag a node to move it.
3. Click a node to inspect it.

## Supported analysis

| Area | Supported |
| --- | --- |
| Functions | Declarations, function and generator expressions, arrow functions, class methods and fields, object methods, anonymous functions (named by position) |
| Calls | Direct calls resolved with lexical scoping, immediately invoked functions, `this.method()`, `Object.method()`, static `Class.method()` |
| Returns | `return` expressions and arrow expression bodies, summarized as written |
| Data flow | Call results through variables and aliases, nested calls, `await`, conditional and logical expressions, parameters passed on |

Every relationship carries a confidence level:

- **Resolved**: direct static evidence.
- **Partial**: a likely target or value that could differ at run time.
- **Unresolved**: external or unknown callee.

## Known limitations

- One file at a time. Imports are not followed; JSX and TypeScript are not targets.
- `new` expressions and callbacks passed as arguments create no call edges.
- Instance methods, inheritance and `super` are not resolved.
- Data flow does not follow transformed values (`a() + 1`, `x.items`), object or array contents, or undeclared globals, and ignores loop order.
- With any syntax error in the file, nothing is reported as a resolved call.
- Analysis runs on the interface thread, so very large files stall the window.
- Very large graphs become hard to read; the layout does not minimize edge crossings.

## Architecture

```text
src/
  analyzer/   Tree-sitter parsing, functions, call resolution, data flow
  models/     Plain analysis results
  graph/      petgraph model, construction, layout and egui renderer
  services/   File loading
  editor/     Highlighted source view
  ui/         Toolbar, panels and inspector
  app.rs      Application state and navigation
```

The analyzer and graph model do not depend on the interface. A file is analyzed once, when opened.

## Contributing

Issues and pull requests are welcome. Before submitting:

```sh
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test
```

Add a test for any change in analysis behavior, and prefer reporting a relationship as partial or unresolved over guessing.

## License

[MIT](LICENSE)
