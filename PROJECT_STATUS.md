# Project status

**Current phase:** Phase 7 (Release) complete. Version 0.4.0.

## Completed

- 0.4: settings window with sections; system theme, accent colors, colorblind-safe lines, graph spacing and line style; recent files, reopen on start, size limit; welcome screen, legend and a new look.
- Analysis runs on its own thread, with a notice and a Cancel button when it is slow.
- Each language implements one `Frontend` trait.
- JavaScript and Python: calls through a variable holding a function, on an object built earlier, on inherited methods and through `super` are linked as partial.
- Roadmap phase 8 (`AGENTS.md`) done. Accuracy of call resolution on `tests/corpus/` (precision / recall): C++ 100% / 93%, JavaScript 100% / 80%, Python 100% / 92%. The corpus is small and written for this; it is not a measure of real-world code. Data flow is not measured.
- File loading with native dialog and error messages.
- C++ parsing: functions, methods, lambdas, macros, namespaces, classes, inheritance, constructors, local headers, smart pointers, chains, container elements, overloads by argument count or exact type and limited data flow.
- Light theme.
- English and Spanish interface (`src/i18n.rs`) and an About window.
- Settings window, saved to `codeatlas/settings.conf` in the system configuration folder.
- JavaScript and Python parsing, function extraction, calls and limited data flow.
- Tree-sitter extraction of functions, parameters, returns, source locations and syntax errors.
- Scope-aware call resolution and limited data-flow analysis.
- `petgraph` graph with an interactive `egui` view: layout, pan, zoom, drag, selection, fit/reset, filters.
- Highlighted source view with navigation and node inspector.
- 3D graph view and per-function views (`docs/VISUALIZATION.md`).
- Node search, focus on selection, 3D view angles, reload with change detection, drag and drop, zoom per panel.
- README, project guides in English and Spanish (`docs/`), MIT license, CI.
- Releases with Linux AppImage and archive (glibc 2.28+) and Windows zip.

## Pending
- 0.4: measure again whether the 3D view got slower (about 1 ms more per frame with 200 functions).
- Manual interface test on Windows, including where settings are saved.
- Release binaries are unsigned.
- AppImage tried only on Debian 13; other distributions are untested.

## Known limitations
- Drag and drop does not work on Wayland, and has not been tried by hand on X11 or Windows.
See the README. Additional implementation limits:

- In JavaScript and Python, a variable is followed only if it is never reassigned, and bases only if there is a single one named in the file. A method replaced from outside its class (`store.save = mock`) is still shown as partial.
- C++ calls through a reassignable function pointer are only partly followed.
- Cancelling discards the result; the abandoned analysis still runs until it ends.
- Python dynamic dispatch, decorators, inheritance and advanced binding patterns are only partially analyzed.
- C++: no full preprocessor and only local headers; see the README for what is not resolved.
- Columns are counted in bytes.
- The 3D view takes about 23 ms per frame with 2000 functions.
- At most 50 syntax errors and 32 origins per consumed value are reported.
- Files over 1 MiB, and everything after a line over 2000 characters, are not highlighted.
- `serde` from the planned stack is not used: nothing is serialized.

## Known bugs
- None known.

## Verification (2027-01-01, Rust 1.101.0)
- Linux (local): `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked`.
- Manual (Linux, virtual display): 2D, 3D, function gallery and pages with `examples/library.js`; search, reload notice and F5; `tests/fixtures/example.py` in 2D, 3D and the gallery; 3D zoom with the buttons and the wheel.
- Manual (0.4.0): settings pages, welcome screen, 2D, 3D, function pages and the light theme on a virtual display (Linux).
- Manual (0.3.0): `tests/fixtures/example.cpp` in 2D and 3D; settings window, saved values restored after a restart.
- Analysis of the 802 system C++ headers in `/usr/include/c++` finished without failures, with and without following their includes.
- Manual: light theme in 2D, 3D and the gallery; a two-file project with a header, a macro and a missing include.

## Next task
Roadmap phase 9: explain why a relationship is partial, then impact of a function.
