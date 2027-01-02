# How to use CodeAtlas and how to read what it shows

[Leer en español](GUIDE.es.md)

CodeAtlas reads a source file and draws how its functions relate. It never runs the code: everything comes from reading it, so it shows what **is written**, not what happens when it runs.

## 1. First steps

1. Click **Open file…** or drag a file onto the window (dragging does not work on Wayland).
2. Languages: JavaScript (`.js`, `.mjs`, `.cjs`), Python (`.py`) and C++ (`.cpp`, `.cc`, `.cxx`, `.hpp`, `.h` and similar). Any other extension is read as JavaScript.
3. The source is on the left, the graph on the right and the inspector below.

If you save the file in another program, CodeAtlas says so and you can reload it.

## 2. Reading the graph

Each **block** is a function and each **line** is a relationship. The arrow gives the direction. In the 2D graph, callers are on the left and what they call on the right.

![A selected function with its neighbors highlighted](images/inspector.png)

### Block colors

| Color | Meaning |
| --- | --- |
| Blue | Function |
| Purple | Method (of a class or object) |
| Green | `(top level)`: code outside any function |
| Ochre | C++ macro |
| Gray | External: could not be tied to a function in the file (a library, a global, something dynamic) |

The same name can appear in several gray blocks when there is no way to know they are the same thing.

### Line colors

| Line | The arrow goes | Meaning |
| --- | --- | --- |
| Blue: call | From the caller to the callee | `a` calls `b` |
| Orange: data | From where the value comes to who receives it | The result of `b`, or a parameter of `a`, is passed as an argument to `c` |
| Green: return | From the called function back to its caller | `b` returns a value and `a` uses it |

Example:

```js
function main() {
  const data = load();   // call main → load; return load → main
  show(data);            // call main → show; data load → show
}
```

Several calls between the same two functions are drawn as one line. A line back to the same block is recursion.

### Solid or dashed

- **Solid:** at least one of the relationships it groups is **resolved**.
- **Dashed:** none is certain. It is not a fault in the program; reading the code is not enough.

The inspector lists every relationship with its level:

| Level | Meaning | Example |
| --- | --- | --- |
| resolved | Direct evidence in the code | Calling a function defined once |
| partial | The likely target, but it could differ at run time | A virtual method, a reassigned function, a value that depends on an `if` |
| unresolved | Unknown target | A library function or `object[name]()` |

**No line** does not prove there is no relationship either: some cases are invisible to the analysis (see section 7).

### When a block is selected

With one click:

- The chosen block has a white border (dark in the light theme).
- **Purple** border: blocks that reach it.
- **Turquoise** border: blocks it reaches.
- A neighbor that goes both ways is shown in purple.
- Everything else dims, and the source marks its lines.

## 3. Moving around

| View | Actions |
| --- | --- |
| 2D graph | Drag the background to pan, scroll to zoom, drag a block to move it |
| 3D graph | Drag to rotate; right or Shift drag to move; scroll to zoom |
| Functions | A list and cards of every function; each has its own page |

Double click a block to open its page.

In **3D**, call depth runs along one axis and distant things look fainter. Position adds no new information: it helps to separate crossings. **Angle**, **Front** and **Above** set the view.

![The graph in perspective](images/graph3d.png)

A **function page** shows what reaches it on the left ("Comes from"), where it goes on the right ("Goes to"), its details and only its own source.

![The page of one function](images/function.png)

### Top bar

- **Fit graph** frames everything; **Reset view** puts the blocks back.
- **Focus selection** (F) goes to the chosen block and its neighbors.
- **Find node** (Ctrl+F) finds a function by name.
- **Calls, Data flow, Returns, External** show or hide each one. In large files, keep only calls to understand the structure.
- **Reload** (F5) reads the file again.

## 4. The inspector

With a block selected it shows:

- **Parameters**, and the lines where each is used.
- **Returns**: each `return` expression as written, not its run-time value.
- Incoming and outgoing **calls and data**, and the returns.

A relationship that is not resolved says **why** underneath, with a button to the line that shows it when there is one.

The **Impact** button replaces the lists with everything that can reach the selected node through calls, directly or not, by distance. Callers that only get there through a partial or unresolved call are listed apart, and have an amber border in the graph.

**Path from here**: press it, then click another function to see the shortest chain of calls between them, call by call. Resolved calls are preferred. If only the way back exists, it says so.

**follow**, next to a parameter or to Returns, lights up where that value travels: into which parameters, and back to which callers. Where the receiving parameter cannot be told (external function, spread argument, destructuring) it says it is not followed further.

**Reading order** walks you through the functions of the file with Previous and Next: the leaves first, or whoever calls first.

The `L12` buttons go to line 12. Names in blue select that function.

## 5. Warnings

- **Syntax errors:** listed above the graph. The rest is analyzed, but no call is marked resolved, because an error can hide something.
- **partial: syntax errors:** that function is affected and its details may be incomplete.
- **headers: N** (C++): how many local `#include "..."` files were read.
- **headers not found:** those files are missing; some calls will stay unresolved.

## 6. Settings

The window (**Settings** or `Ctrl` + `,`) has five sections:

- **Appearance:** language, theme (dark, light or the system's), accent color, interface size and colorblind-safe colors.
- **Graph:** room between nodes, line width and shape, how visible unrelated nodes stay, wheel speed, legend, 3D grid, and the view and relationships a file opens with.
- **Code:** line numbers.
- **Files:** change notices, recent files, reopening the last one on start and the largest size (8 MB at first).
- **Shortcuts:** the list of keys and gestures.

## 7. What the analysis does not see

- One file is shown at a time. Imports are not followed. In C++ only the declarations of local headers are read.
- It does not know what happens at run time: values, conditions, how often something repeats.
- Transformed values (`a() + 1`, `data.items`) and the contents of lists or objects are not followed.
- There is no full C++ preprocessor.

The full list is in [Known limitations](../README.md#known-limitations).

## 8. How it works inside

```text
file → load → syntax tree (Tree-sitter) → functions, calls and data → graph (petgraph) → drawing (egui)
```

A file is analyzed once, when opened. Every module is described in [OVERVIEW.md](OVERVIEW.md).
