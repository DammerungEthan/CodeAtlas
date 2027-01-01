<div align="center">

<img src="packaging/linux/codeatlas.svg" width="96" alt="CodeAtlas icon">

# CodeAtlas

**See how a JavaScript or Python file fits together.**

A native desktop app, written in Rust, that turns source code into an interactive map of functions, calls and data flow.

[![Release](https://img.shields.io/github/v/release/DammerungEthan/CodeAtlas)](https://github.com/DammerungEthan/CodeAtlas/releases/latest)
[![CI](https://github.com/DammerungEthan/CodeAtlas/actions/workflows/ci.yml/badge.svg)](https://github.com/DammerungEthan/CodeAtlas/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Platforms](https://img.shields.io/badge/platforms-Linux%20%7C%20Windows-informational)

[Download](https://github.com/DammerungEthan/CodeAtlas/releases/latest) · [Project guide](docs/OVERVIEW.md) · [Guía en español](docs/OVERVIEW.es.md)

<br>

<img src="docs/images/inspector.png" alt="A function selected: its neighbors highlighted in the graph, its source marked and its details in the inspector">

</div>

## Why

Reading an unfamiliar file means jumping between definitions and keeping the connections in your head. CodeAtlas draws them for you: who calls whom, where each value goes and what comes back.

The analysis is **purely static**. Your code is never executed and never leaves your computer.

## Features

### The whole file at a glance

Functions, methods, top-level code and external calls, laid out from callers to callees. **Blue** lines are calls, **orange** lines are data and **green** lines are returned values.

![Graph of a small lending library with calls, data flow and returns](docs/images/graph.png)

### Only what you need

Turn off any kind of relationship or hide external calls to read the structure on its own.

![The same file showing only calls between its own functions](docs/images/calls.png)

### And also

- **Click a function** to highlight its neighbors, jump to its source and inspect parameters, returns and relationships.
- **Pan, zoom and drag** nodes; fit to screen or reset the layout.
- **Syntax highlighting** with line navigation from the inspector.
- **Honest results:** dashed lines mark whatever could not be fully established.
- **Broken files welcome:** syntax errors are listed and the rest is still analyzed.

## Download

Get the latest version from the [releases page](https://github.com/DammerungEthan/CodeAtlas/releases/latest).

| System | File | Notes |
| --- | --- | --- |
| Linux x86_64 | `.AppImage` | glibc 2.28 or newer, no installation |
| Linux x86_64 | `.tar.gz` | Same binary, unpacked |
| Windows x86_64 | `.zip` | Unsigned; Windows may warn you |

```sh
chmod +x codeatlas-*.AppImage
./codeatlas-*.AppImage
```

Linux needs a desktop session with OpenGL or Vulkan; the file dialog uses the XDG desktop portal. The AppImage has been tried on Debian 13. The Windows build passes the automated tests but its interface has not been tried by hand, so [reports](https://github.com/DammerungEthan/CodeAtlas/issues) are very welcome.

## Quick start

1. Click **Open file…** and choose a `.js`, `.mjs`, `.cjs` or `.py` file. [`examples/library.js`](examples/library.js) is the one in the screenshots.
   Files with other extensions or no extension use the JavaScript parser.
2. Drag the background to pan, scroll to zoom, drag a node to move it.
3. Click a node to inspect it.

## Build from source

You need a stable Rust toolchain ([rustup](https://rustup.rs)) and a C compiler for the Tree-sitter grammar: `build-essential` on Debian or Ubuntu, or the *Desktop development with C++* workload of the Visual Studio Build Tools on Windows.

```sh
git clone https://github.com/DammerungEthan/CodeAtlas.git
cd CodeAtlas
cargo run --release
```

## Supported analysis

| Area | Supported |
| --- | --- |
| Functions | JavaScript declarations, expressions, arrows, class and object methods; Python functions, async functions, class methods and lambdas |
| Calls | Direct calls with lexical scoping, immediately invoked functions, JavaScript members and Python `self`, `cls` and class members where identifiable |
| Returns | `return` expressions, JavaScript arrow bodies and Python lambda bodies, summarized as written |
| Data flow | Call results through variables and aliases, nested calls, `await`, conditional and logical expressions, parameters passed on |

Every relationship carries a confidence level:

- **Resolved:** direct static evidence.
- **Partial:** a likely target or value that could differ at run time.
- **Unresolved:** external or unknown callee.

## Known limitations

- One file at a time. Imports are not followed; JSX and TypeScript are not targets.
- Python member calls are partial. Dynamic dispatch, inheritance, decorators and instance construction are not fully resolved. Comprehensions and advanced Python binding patterns have limited support.
- JavaScript `new` expressions and callbacks passed as arguments create no call edges.
- Calls on constructed instances, inherited methods and `super` are not resolved.
- Data flow does not follow transformed values (`a() + 1`, `x.items`), object or array contents, or undeclared globals, and ignores loop order.
- With any syntax error in the file, nothing is reported as a resolved call.
- Analysis runs on the interface thread, so very large files stall the window.
- Large graphs get dense; the layout does not minimize edge crossings.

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

The analyzer and graph model do not depend on the interface. A file is analyzed once, when opened. Built with [egui](https://github.com/emilk/egui), [Tree-sitter](https://tree-sitter.github.io), [petgraph](https://github.com/petgraph/petgraph) and [syntect](https://github.com/trishume/syntect).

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
