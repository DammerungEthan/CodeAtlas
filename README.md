<div align="center">

<img src="packaging/linux/codeatlas.svg" width="96" alt="CodeAtlas icon">

# CodeAtlas

**See how a JavaScript, Python or C++ file fits together.**

A native desktop app, written in Rust, that turns source code into an interactive 2D or 3D map of functions, calls and data flow.

[![Release](https://img.shields.io/github/v/release/DammerungEthan/CodeAtlas)](https://github.com/DammerungEthan/CodeAtlas/releases/latest)
[![CI](https://github.com/DammerungEthan/CodeAtlas/actions/workflows/ci.yml/badge.svg)](https://github.com/DammerungEthan/CodeAtlas/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Platforms](https://img.shields.io/badge/platforms-Linux%20%7C%20Windows-informational)

[Download](https://github.com/DammerungEthan/CodeAtlas/releases/latest) · [How to read it](docs/GUIDE.md) · [Cómo interpretarlo](docs/GUIDE.es.md) · [Project guide](docs/OVERVIEW.md) · [Guía en español](docs/OVERVIEW.es.md)

<br>

<img src="docs/images/inspector.png" alt="A function selected: its neighbors highlighted in the graph, its source marked and its details in the inspector">

</div>

## Why

Reading an unfamiliar file means jumping between definitions and keeping the connections in your head. CodeAtlas draws them for you: who calls whom, where each value goes and what comes back.

The analysis is **purely static**. Your code is never executed and never leaves your computer.

## Features

### The whole file at a glance

Functions, methods, top-level code and external calls, laid out from callers to callees. **Blue** lines are calls, **orange** lines are data and **green** lines are returned values. Turn off any kind of relationship or hide external calls to read the structure on its own.

### In three dimensions

Switch to **3D graph** to rotate around the same graph: call depth runs along one axis and the functions of each depth spread out around it.

![The graph in perspective with one method and its neighbors highlighted](docs/images/graph3d.png)

### One function at a time

**Functions** shows every function as a card, with a search box.

![A gallery of function cards with their signatures and call counts](docs/images/functions.png)

Open one to see what reaches it, where its results go, its parameters and returns, and only its own source.

![The page of one function: a diagram of its neighbors and tables of its relationships](docs/images/function.png)

[How the views were designed](docs/VISUALIZATION.md) ([en español](docs/VISUALIZATION.es.md)).

### And also

- **Click a function** to highlight its neighbors, jump to its source and inspect parameters, returns and relationships.
- **Pan, zoom and drag** nodes; fit to screen or reset the layout.
- **Zoom each panel on its own** with its - and + buttons.
- **Find any node** by name (Ctrl+F) and **focus** on it and its neighbors (F).
- **Stays current:** it notices when the file is saved and offers to reload it (F5).
- **Syntax highlighting** with line navigation from the inspector.
- **English or Spanish** interface, following the system language on first start (on Windows it starts in English).
- **Settings:** language, light or dark theme, interface size, the view and relationships a file opens with, the 3D grid and change notices.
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

1. Click **Open file…** (or drag a file onto the window) and choose a `.js`, `.mjs`, `.cjs`, `.py`, `.cpp`, `.cc`, `.cxx`, `.c++`, `.hpp`, `.hh`, `.hxx`, `.h++` or `.h` file. [`examples/library.js`](examples/library.js) is the one in the screenshots.
   Files with other extensions or no extension use the JavaScript parser.
2. Drag the background to pan, scroll to zoom, drag a node to move it.
3. Click a node to inspect it; double click it to open its page.
4. Switch between **2D graph**, **3D graph** and **Functions** in the top bar. In 3D, dragging rotates, right or Shift dragging moves, and **Angle**, **Front** and **Above** set the view. Names show once you are close enough to read them.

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
| Functions | JavaScript declarations, expressions, arrows, class and object methods; Python functions, async functions, class methods and lambdas; C++ functions, methods, constructors, operators, templates, lambdas and function-like macros |
| Calls | Direct calls with lexical scoping, immediately invoked functions, JavaScript members and Python `self`, `cls` and class members where identifiable, functions held in a variable, built instances, inherited methods and `super`; C++ namespaces, classes and inheritance, constructors, variables with a written type, smart pointers, chains such as `a.b()->c()`, elements of standard containers, and overloads told apart by argument count or exact type |
| Returns | `return` expressions, JavaScript arrow bodies and Python lambda bodies, and C++ `co_return`, summarized as written |
| Data flow | Call results through variables and aliases, nested calls, `await`, conditional and logical expressions, parameters passed on |

Every relationship carries a confidence level:

- **Resolved:** direct static evidence.
- **Partial:** a likely target or value that could differ at run time.
- **Unresolved:** external or unknown callee.

## Known limitations

- One file is shown at a time. Imports are not followed; JSX, TypeScript and C are not targets.
- C++ is read without a compiler. Of the `#include "..."` files, found beside the file or in an `include` folder, only declarations are used; system headers are not read.
- There is no full preprocessor: both sides of `#if` are read, macros without parameters are not expanded (those that only annotate a declaration are removed), and calls made inside a macro are shown from the macro.
- In C++, overloads with the same argument count are resolved only when the written types of the arguments match one exactly; conversions and computed arguments are not followed. Implicit operator and destructor calls, and default construction of fields create no resolved call edges. Values written through reference parameters are not followed.
- Python member calls are partial. Dynamic dispatch and decorators are not resolved. Comprehensions and advanced Python binding patterns have limited support.
- JavaScript `new` expressions and callbacks passed as arguments create no call edges.
- In JavaScript and Python, calls through a variable, on a built instance, to inherited methods and through `super` are shown as partial. A reassigned variable, several base classes or an imported base are not followed.
- Data flow does not follow transformed values (`a() + 1`, `x.items`), object or array contents, or undeclared globals, and ignores loop order.
- With any syntax error in the file, nothing is reported as a resolved call.
- Dragging files onto the window does not work on Wayland, which the windowing library does not support yet.
- Analysis runs on the interface thread, so very large files stall the window.
- Large graphs get dense; the layouts do not minimize edge crossings.
- The 3D view is drawn on the processor and is not fluid with thousands of functions.

## Architecture

```text
src/
  analyzer/   Tree-sitter parsing, functions, call resolution, data flow
  models/     Plain analysis results
  graph/      petgraph model, construction, layout and egui renderer
  services/   File loading and settings
  editor/     Highlighted source view
  ui/         Toolbar, panels, inspector and function views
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
