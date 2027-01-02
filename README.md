<div align="center">

<img src="packaging/linux/codeatlas.svg" width="96" alt="CodeAtlas icon">

# CodeAtlas

### Open a file. See how it works.

A native desktop app, written in Rust, that turns a **JavaScript**, **Python** or **C++** file into an interactive map of its functions, calls and data flow.

[![Release](https://img.shields.io/github/v/release/DammerungEthan/CodeAtlas)](https://github.com/DammerungEthan/CodeAtlas/releases/latest)
[![CI](https://github.com/DammerungEthan/CodeAtlas/actions/workflows/ci.yml/badge.svg)](https://github.com/DammerungEthan/CodeAtlas/actions/workflows/ci.yml)
[![License: Apache 2.0](https://img.shields.io/badge/license-Apache%202.0-blue.svg)](LICENSE)
![Platforms](https://img.shields.io/badge/platforms-Linux%20%7C%20Windows-informational)
![Rust](https://img.shields.io/badge/built%20with-Rust-orange)

**[Download](https://github.com/DammerungEthan/CodeAtlas/releases/latest)** · [How to read it](docs/GUIDE.md) · [Guía en español](docs/GUIDE.es.md) · [Project guide](docs/OVERVIEW.md)

<br>

<img src="docs/images/inspector.png" alt="The function lend is selected: its neighbors are highlighted in the graph, its source is marked and its calls, data and returns are listed below">

</div>

> [!NOTE]
> The analysis is **purely static**. CodeAtlas never runs your code and never sends it anywhere.

## Why

Reading an unfamiliar file means jumping between definitions and holding the connections in your head. CodeAtlas draws them, so you can ask the picture instead:

| You want to know | Where to look |
| --- | --- |
| Where does this file start? | The left side of the 2D graph: callers come before what they call |
| Who uses this function? | Select it: everything that reaches it is outlined in purple |
| What does it touch? | Turquoise marks everything it reaches |
| Where does this value go? | Orange lines follow arguments, green lines follow returned values |
| How sure is that link? | Solid means direct evidence, dashed means not fully established |

## In ten lines

```js
function load() { return [1, 2, 3]; }
function show(items) { console.log(items); }

function main() {
  const data = load();
  show(data);
}
```

CodeAtlas reads that and draws these relationships between your functions:

```mermaid
flowchart LR
    main -- calls --> load
    main -- calls --> show
    load -. "returns to" .-> main
    load == "data" ==> show
```

Nobody executed anything: the link from `load` to `show` comes from following the variable `data`.

## A tour

### Rotate it in 3D

Call depth runs along one axis, and the functions of each depth spread around it, which pulls crossing lines apart.

![The same graph in perspective, with the selected function and its neighbors highlighted](docs/images/graph3d.png)

### Browse every function

A card for each one, with its signature, its lines and how often it is called.

![A gallery of function cards with their signatures and call counts](docs/images/functions.png)

### Focus on one

Its own page: what comes in on the left, where it goes on the right, then parameters, returns, every relationship and only its source.

![The page of the function lend: a diagram of its neighbors and tables of its relationships](docs/images/function.png)

### C++, and a light theme

Namespaces, classes, constructors, templates and lambdas, with calls resolved through them.

![A C++ file in the light theme, with namespaced functions and methods in the graph](docs/images/cpp-light.png)

<details>
<summary><b>Everything else it does</b></summary>

<br>

- Pan, zoom and drag nodes; fit the graph to the window or reset the layout.
- Zoom each panel on its own.
- Find any function by name and focus on it and its neighbors.
- Show or hide calls, data flow, returns and external calls.
- Jump from any relationship to its line in the highlighted source.
- Notices when the file is saved by another program and offers to reload it.
- Analyzes in the background: the window keeps responding, and you can cancel.
- English and Spanish interface, following the system language on first start (on Windows it starts in English).
- A settings window to choose the theme (dark, light or the system's) and accent color, colorblind-safe lines, node spacing, line width and shape, and more.
- Keeps your recent files and can reopen the last one.
- Files with syntax errors still open: the errors are listed and the rest is analyzed.

</details>

## Download

Get it from the [latest release](https://github.com/DammerungEthan/CodeAtlas/releases/latest). There is nothing to install.

| System | File |
| --- | --- |
| Linux x86_64 | `.AppImage` (recommended) or `.tar.gz` |
| Windows x86_64 | `.zip` |

**Linux**

```sh
chmod +x codeatlas-*.AppImage
./codeatlas-*.AppImage
```

It needs glibc 2.28 or newer and a desktop session with OpenGL or Vulkan; the file dialog uses the XDG desktop portal. Without FUSE, add `--appimage-extract-and-run`.

**Windows:** unpack the `.zip` and run `codeatlas.exe`. The binaries are not signed, so Windows may warn you.

Each release includes `SHA256SUMS` (`sha256sum -c SHA256SUMS --ignore-missing`).

> [!IMPORTANT]
> The AppImage has only been tried on Debian 13, and the Windows build passes the automated tests but its interface has not been tried by hand. [Reports](https://github.com/DammerungEthan/CodeAtlas/issues) from other systems are very welcome.

## Quick start

1. Click **Open file…**, or drag a file onto the window. [`examples/library.js`](examples/library.js) is the one in the screenshots.
2. Click a function to inspect it. Double click it to open its page.
3. Switch between **2D graph**, **3D graph** and **Functions** in the top bar.

| Action | How |
| --- | --- |
| Pan / zoom the graph | Drag the background / scroll |
| Move a node | Drag it |
| Rotate / move in 3D | Drag / right or Shift drag |
| Find a function | `Ctrl` + `F` |
| Focus on the selection | `F` |
| Reload the file | `F5` |
| Open a file / settings | `Ctrl` + `O` / `Ctrl` + `,` |

Recognized files: `.js` `.mjs` `.cjs` `.py` `.cpp` `.cc` `.cxx` `.c++` `.hpp` `.hh` `.hxx` `.h++` `.h`. Anything else is read as JavaScript.

## What it understands

| | JavaScript | Python | C++ |
| --- | --- | --- | --- |
| **Functions** | Declarations, expressions, arrows, class and object methods | Functions, `async`, methods, lambdas | Functions, methods, constructors, operators, templates, lambdas, function-like macros |
| **Calls** | Lexical scoping, immediately invoked functions, object and class members | Lexical scoping, `self`, `cls`, class members | Namespaces, classes, overloads, chains like `a.b()->c()`, smart pointers, container elements |
| **Further** | Functions in variables, built instances, inheritance, `super` | Functions in variables, built instances, inheritance, `super()` | Inheritance, virtual methods, local headers |
| **Data** | Variables, aliases, `await`, conditionals, parameters passed on | The same | The same, with `co_await` |

## How much can you trust it

CodeAtlas would rather leave a line out than invent one. Every relationship says how sure it is:

| Level | Meaning |
| --- | --- |
| **Resolved** | Direct static evidence |
| **Partial** | The likely target, but it could differ at run time |
| **Unresolved** | External or unknown callee |

You can also ask the graph:

- **Why?** Select a function and the inspector says why each link is not resolved, and on which line that shows.
- **Impact:** everything that can reach it through calls, with the uncertain part kept apart.
- **Path from here:** how it reaches another function, call by call.
- **Follow:** where a parameter or a result travels. It stops where the receiving parameter is not known.
- **Reading order:** a tour of the functions, leaves first or callers first.

Call resolution is also measured in CI against [annotated programs](tests/corpus) that say what really runs:

| | Drawn links that are right | Real links found |
| --- | --- | --- |
| C++ | 14 of 14 | 14 of 15 |
| JavaScript | 12 of 12 | 12 of 15 |
| Python | 11 of 11 | 11 of 12 |

These programs are small and were written to probe the analyzer, so read the numbers as a guard against regressions, **not** as accuracy on your code. Data flow is not measured. A wrong link marked *resolved* fails the build.

## Known limitations

- One file is shown at a time. Imports are not followed. JSX, TypeScript and C are not supported.
- Data flow does not follow transformed values (`a() + 1`, `x.items`), the contents of objects or arrays, or undeclared globals, and ignores loop order.
- With any syntax error in the file, no call is reported as resolved.
- Analysis needs far more memory than the file takes. Files over 8 MB are refused unless you raise the limit in Settings.
- Large graphs get dense; the layouts do not minimize edge crossings.
- The 3D view is drawn on the processor and is not fluid with thousands of functions.
- Dragging files onto the window does not work on Wayland.
- Cancelling discards the result, but the abandoned analysis runs until it ends.

<details>
<summary><b>JavaScript and Python</b></summary>

<br>

- A variable holding a function or an object is followed only if it is never reassigned; a base class only if there is a single one, defined in the file. These links are partial.
- A method replaced from outside its class (`store.save = mock`) is still shown as partial.
- JavaScript `new` expressions and callbacks passed as arguments create no call edges.
- Python dynamic dispatch and decorators are not resolved. Comprehensions and advanced binding patterns have limited support.

</details>

<details>
<summary><b>C++</b></summary>

<br>

- The code is read without a compiler. From `#include "..."` files, found beside the file or in an `include` folder, only declarations are used; system headers are not read.
- There is no full preprocessor: both sides of `#if` are read, macros without parameters are not expanded (those that only annotate a declaration are removed), and calls inside a macro are shown from the macro.
- Overloads with the same number of arguments are told apart only when the written types match one exactly.
- Implicit operator and destructor calls, and default construction of fields, create no resolved edges. Values written through reference parameters are not followed.

</details>

## Build from source

You need stable Rust ([rustup](https://rustup.rs)) and a C/C++ compiler for the Tree-sitter grammars: `build-essential` on Debian or Ubuntu, or the *Desktop development with C++* workload of the Visual Studio Build Tools on Windows.

```sh
git clone https://github.com/DammerungEthan/CodeAtlas.git
cd CodeAtlas
cargo run --release
```

## How it works

```mermaid
flowchart LR
    file[Source file] --> tree[Syntax tree<br/>Tree-sitter]
    tree --> analysis[Functions, calls<br/>and data flow]
    analysis --> graph[Graph<br/>petgraph]
    graph --> screen[Interactive views<br/>egui]
```

```text
src/
  analyzer/   Parsing, functions, call resolution, data flow; one frontend per language
  models/     Plain analysis results
  graph/      petgraph model, construction, layout and renderer
  services/   File loading, settings, recent files and background work
  editor/     Highlighted source view
  ui/         Toolbar, panels, inspector, function views and windows
  i18n.rs     English and Spanish texts
```

The analyzer and the graph model know nothing about the interface, and a file is analyzed once, when opened. Built with [egui](https://github.com/emilk/egui), [Tree-sitter](https://tree-sitter.github.io), [petgraph](https://github.com/petgraph/petgraph) and [syntect](https://github.com/trishume/syntect). More: [project guide](docs/OVERVIEW.md), [design of the views](docs/VISUALIZATION.md).

## Where it is going

The direction is to move from drawing code to **answering questions about it**: what changed since the last commit, and then whole projects. These are proposals, described in the [roadmap](AGENTS.md#roadmap).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) ([español](docs/CONTRIBUTING.es.md)), whether or not you use an AI tool; if you do, saying so is required. Issues and pull requests are welcome, and a small file that CodeAtlas gets wrong is one of the most useful things you can send. Before submitting:

```sh
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test
```

Add a test for any change in analysis behavior (a case in [`tests/corpus`](tests/corpus) for call resolution), and prefer reporting a relationship as partial or unresolved over guessing. A new language implements one trait, `Frontend`.

## License

[Apache 2.0](LICENSE). If you redistribute CodeAtlas or a work based on it, keep the credit in [NOTICE](NOTICE). Versions up to 0.4.0 remain under MIT.
