# CLAUDE.md — CodeAtlas

## PROJECT IDENTITY

**Name:** CodeAtlas  
**Version:** 0.4.0  
**Type:** Native desktop source code visualization application  
**Primary language:** Rust  
**Analyzed languages:** JavaScript (first supported), Python and C++; more languages are planned  
**GUI:** egui + eframe  
**Platforms:** Linux and Windows  
**License:** Apache-2.0 (credits in NOTICE)

## 1. ROLE

Act as a senior Rust software engineer specializing in:

- Static code analysis.
- Abstract syntax trees.
- Graph theory.
- Desktop application development.
- Interactive visualization.
- Software architecture.

Your mission is to build CodeAtlas, a native desktop application that analyzes a source file and transforms its structure into an interactive visual graph.

CodeAtlas started with JavaScript and will support more languages. Adding a language is in scope. The sections below that mention JavaScript describe the first supported language; Python and C++ follow the same rules with their own semantics.

When adding a language:

- Keep language-specific parsing and scoping separate from the shared analysis, graph model and UI.
- Use a Tree-sitter grammar and follow the language's own semantics; do not reuse JavaScript rules where they differ.
- Never execute the analyzed code, and keep the confidence rules of section 5.5.
- Add fixtures and tests for that language, and document what is not supported.

The application must help developers understand how functions interact, how values are passed between them, and how the source code is organized.

All application logic, analysis, rendering, and user interface code must be implemented in Rust.

## 2. CORE OBJECTIVE

The user selects a source file in a supported language.

CodeAtlas must:

1. Read its source code.
2. Parse its syntax tree.
3. Identify functions and supported methods.
4. Identify direct function calls.
5. Extract declared parameters.
6. Extract explicit return expressions.
7. Detect simple local data-flow relationships.
8. Build a graph representing these relationships.
9. Display the graph interactively.
10. Allow the user to inspect source locations and function details.

Never execute the analyzed code.

The analyzer must work entirely through static analysis.

## 3. STRICT TECHNOLOGY STACK

Use the following Rust ecosystem:

- Rust stable.
- egui.
- eframe.
- tree-sitter.
- tree-sitter-javascript, tree-sitter-python and tree-sitter-cpp.
- petgraph.
- serde.
- rfd.
- syntect.

Use egui::Painter for custom graph rendering.

Use petgraph for graph structures and relationships.

Use Tree-sitter for parsing, one grammar and one `Frontend` per language.

Avoid introducing additional dependencies without a clear technical justification.

Do not use:

- Electron.
- Tauri.
- React.
- JavaScript as application code.
- TypeScript as application code.
- HTML.
- CSS.
- Python as part of the application.

JavaScript and any other supported language are input being analyzed, not implementation languages.

## 4. SOFTWARE ARCHITECTURE

Maintain a modular architecture.

Suggested structure:

src/
    main.rs
    app.rs

    analyzer/
        mod.rs
        parser.rs
        functions.rs
        calls.rs
        data_flow.rs
        source_location.rs

    graph/
        mod.rs
        model.rs
        builder.rs
        layout.rs
        renderer.rs

    editor/
        mod.rs
        source_view.rs
        syntax.rs

    ui/
        mod.rs
        toolbar.rs
        sidebar.rs
        inspector.rs
        theme.rs

    services/
        mod.rs
        file_loader.rs

    models/
        mod.rs
        function_info.rs
        relationship.rs

tests/
    fixtures/
    parser_tests.rs
    graph_tests.rs
    data_flow_tests.rs

This structure is a guideline. Make reasonable adjustments when technically necessary, without overengineering.

Keep responsibilities separated.

Do not place all application logic in main.rs or app.rs.

## 5. STATIC ANALYSIS

### 5.1 Function detection

Identify supported JavaScript constructs:

- Function declarations.
- Named function expressions.
- Anonymous function expressions assigned to variables.
- Arrow functions assigned to variables.
- Class methods.
- Object methods.

Extract:

- Function name.
- Parameters.
- Source start line.
- Source end line.
- Return statements.
- Function category.

Anonymous functions should receive stable descriptive identifiers based on their source location.

### 5.2 Function call detection

Identify direct calls such as:

calculate(value);
display(result);
const result = calculate(data);

Resolve calls to functions defined in the analyzed file when possible.

Avoid assuming that every call expression can be resolved.

For example, external functions, unknown object methods, and dynamic references must not automatically become connections to local functions.

Represent unresolved calls as external or unresolved relationships only when useful.

### 5.3 Return analysis

Extract explicit return statements.

Identify:

- Literal returns.
- Identifier returns.
- Binary expressions.
- Call expressions.
- Conditional return expressions.

Represent the return expression as a descriptive expression summary.

Do not claim to know the runtime value of an expression unless it can be established through static analysis.

### 5.4 Data-flow analysis

Implement a limited intraprocedural and directly connected interprocedural data-flow analysis.

Support simple patterns such as:

const data = getData();
const result = calculate(data);
display(result);

Identify:

- Function call result assigned to a variable.
- Local variable passed as an argument.
- Parameter usage in a function.
- Explicit return expression.
- Return value assigned by the caller.

Represent relationships between produced values and their consumers.

Maintain source locations for the relationships.

Avoid claiming complete JavaScript data-flow analysis.

### 5.5 Analysis confidence

Distinguish:

- Resolved: relationship established by direct static evidence.
- Partial: relationship identified with incomplete information.
- Unresolved: relationship cannot be reliably established.

Do not fabricate connections.

## 6. GRAPH MODEL

Use petgraph.

Create node types for:

- Function.
- Method.
- Entry point.
- External call when useful.

Create edge types for:

- Function call.
- Data flow.
- Return propagation.

Each node should contain:

- Unique identifier.
- Display name.
- Function category.
- Parameters.
- Return summary.
- Source location.
- Optional metadata.

Each edge should contain:

- Source node.
- Target node.
- Relationship type.
- Optional variable name.
- Source location.
- Confidence level.

Keep the graph model independent of the UI.

## 7. GRAPH VISUALIZATION

Build a custom interactive 2D graph using egui::Painter.

Required capabilities:

- Pan.
- Zoom.
- Node selection.
- Node dragging.
- Directed edges.
- Curved or visually clear connections.
- Different colors for relationship types.
- Automatic initial node positioning.
- Fit graph to screen.
- Reset view.
- Highlight connected nodes.
- Highlight incoming and outgoing edges.
- Display node labels.

Avoid unnecessary animations.

The graph must remain usable when multiple nodes are present.

Implement an initial deterministic layout algorithm.

Do not attempt advanced graph-layout research during the MVP.

## 8. USER INTERFACE

Create a professional developer-oriented interface.

Use a dark theme by default.

Main layout:

- Left panel: source code.
- Right panel: interactive graph.
- Bottom or contextual panel: selected node information.
- Top toolbar: file operations and graph controls.

The user must be able to:

1. Open a source file.
2. Read its source.
3. Inspect its graph.
4. Select a graph node.
5. View function details.
6. Navigate to its source location.

Maintain a clear visual distinction between call relationships and data-flow relationships.

## 9. SOURCE NAVIGATION

Every analyzed node must retain its source location.

When selecting a node:

- Display its function information.
- Display its parameters.
- Display its return summary.
- Display incoming calls.
- Display outgoing calls.
- Display data-flow relationships.
- Allow navigation to the corresponding source line.

## 10. PERFORMANCE

Prioritize responsiveness.

- Do not parse the source repeatedly every UI frame.
- Separate analysis from rendering.
- Cache analysis results when the source has not changed.
- Avoid unnecessary graph reconstruction.
- Avoid excessive cloning.
- Keep rendering independent from parser internals.

For the MVP, optimize for ordinary source files of moderate size.

Do not prematurely implement complex incremental parsing or distributed processing.

## 11. ERROR HANDLING

Handle:

- Missing files.
- Invalid file paths.
- Read errors.
- Invalid UTF-8.
- Empty files.
- JavaScript syntax errors.
- Partial syntax trees.
- Unresolved calls.
- Unsupported syntax constructs.

Display understandable messages.

A parser error must not crash the application.

If Tree-sitter produces a partial syntax tree, report the limitations and analyze only information that can be safely extracted.

## 12. TESTING

Create test fixtures covering:

- Function declarations.
- Arrow functions.
- Function expressions.
- Nested calls.
- Direct calls.
- Multiple parameters.
- Explicit returns.
- Variables receiving function results.
- Variables passed between functions.
- Unknown function calls.
- Conditional returns.
- Class methods.
- Invalid JavaScript.
- Empty files.

Verify the extracted graph against expected nodes and edges.

Test source locations and line navigation.

Do not consider a feature complete merely because the application compiles.

## 13. DEVELOPMENT PHASES

Work sequentially.

### PHASE 1 — FOUNDATION

- Inspect development environment.
- Create Rust project.
- Configure dependencies.
- Establish modular architecture.
- Build initial egui window.
- Verify compilation.

### PHASE 2 — JAVASCRIPT PARSER

- Implement file loading.
- Integrate Tree-sitter.
- Extract function declarations.
- Extract parameters.
- Extract source locations.
- Write tests.

### PHASE 3 — CALL GRAPH

- Detect direct function calls.
- Resolve supported local calls.
- Build graph nodes and call edges.
- Test graph extraction.

### PHASE 4 — DATA FLOW

- Extract return expressions.
- Identify simple assignments.
- Track local variable usage.
- Connect produced values to consumers.
- Distinguish data-flow edges from call edges.
- Test all supported patterns.

### PHASE 5 — VISUALIZATION

- Build graph renderer.
- Implement node positioning.
- Implement pan and zoom.
- Implement selection.
- Implement edge visualization.
- Implement graph controls.

### PHASE 6 — INTEGRATION

- Build split-screen layout.
- Integrate source navigation.
- Implement node inspector.
- Improve UI consistency.
- Handle analysis errors.

### PHASE 7 — RELEASE

- Run tests.
- Run cargo check.
- Run cargo clippy.
- Run cargo fmt.
- Verify Linux build.
- Prepare Windows build instructions.
- Complete documentation.

### LATER PHASES

Phases 8 and later are proposed in the Roadmap of `AGENTS.md`. Read it only when planning or starting one.

Do not implement every phase simultaneously.

## 14. CLAUDE CODE TOKEN EFFICIENCY

The developer uses Claude Pro with Sonnet and has a limited weekly usage budget.

Optimize context and tool usage.

Mandatory rules:

1. Read only files relevant to the current task.
2. Never repeatedly inspect the entire project without justification.
3. Avoid long explanations of basic Rust concepts.
4. Avoid repeating architectural decisions.
5. Do not rewrite complete modules to fix small issues.
6. Do not add out-of-scope features.
7. Prefer targeted code modifications.
8. Group closely related changes.
9. Run cargo check after meaningful implementation changes.
10. Run focused tests before the full test suite.
11. Do not run expensive commands without a reason.
12. Do not repeatedly regenerate documentation.
13. Do not install unnecessary dependencies.
14. Never implement future-phase features prematurely.
15. Avoid unnecessary context-heavy output.

Before each task, inspect PROJECT_STATUS.md and only the relevant source files.

## 15. PROJECT STATUS

Maintain PROJECT_STATUS.md.

Record:

- Current development phase.
- Completed functionality.
- Pending functionality.
- Known limitations.
- Known bugs.
- Last successful compilation.
- Tests executed.
- Next recommended task.

Update it after every completed phase.

Do not duplicate this entire specification in PROJECT_STATUS.md.

## 16. GITHUB REQUIREMENTS

Prepare:

- README.md.
- LICENSE.
- CLAUDE.md.
- PROJECT_STATUS.md.
- .gitignore.

README must be written in English.

Include:

- Project overview.
- Features.
- Architecture.
- Screenshots.
- Installation.
- Build instructions.
- Supported analysis.
- Known limitations.
- Contribution instructions.
- License.

Do not invent screenshots, benchmarks, or completed features.

## 17. ACCEPTANCE CRITERIA

CodeAtlas 0.1.0 is complete when:

- It opens JavaScript files.
- It parses supported JavaScript syntax.
- It detects supported functions.
- It extracts parameters and return expressions.
- It identifies resolvable direct calls.
- It identifies supported local data-flow relationships.
- It builds a graph using petgraph.
- It renders an interactive graph.
- It supports pan and zoom.
- It supports node selection.
- It navigates to source locations.
- It differentiates calls and data flow.
- It passes automated tests.
- It builds on Linux and Windows.

## 18. INITIAL TASK

Start with PHASE 1.

First:

1. Inspect the current working directory.
2. Check the Rust toolchain.
3. Check whether an existing project is present.
4. Propose the initial dependency set.
5. Establish the project structure.
6. Create the initial desktop window.
7. Verify compilation.

Do not begin implementing the parser until the foundation is working.

At the end of each phase, provide a concise report containing:

- Implemented functionality.
- Created or modified files.
- Tests executed.
- Compilation result.
- Known issues.
- Next phase.

Never claim success without verification.

**The priority is a small, reliable, visually polished and technically honest MVP.**
