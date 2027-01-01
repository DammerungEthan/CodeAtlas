# CodeAtlas

A native desktop application, written in Rust, that statically analyzes a JavaScript file and will visualize its functions and their relationships as an interactive graph. The analyzed code is never executed.

> **Status:** early development (0.1.0). The graph view does not exist yet.

## Features so far

- Open a JavaScript file and read its source with line numbers.
- List functions with their parameters, category and line range: declarations, function expressions, arrow functions, class methods and object methods.
- Detect direct calls, resolve them following lexical scoping, and label each one resolved, partial or unresolved.
- Summarize return expressions and follow call results and parameters through local variables.
- Build a graph of calls, data flow and returned values (shown as text for now).
- Report syntax errors and mark results affected by them.

## Build

Requires a stable Rust toolchain and a C compiler (for Tree-sitter). The file dialog on Linux uses the XDG desktop portal.

```sh
cargo run --release
cargo test
```

Only Linux has been verified so far.

## License

[MIT](LICENSE)
