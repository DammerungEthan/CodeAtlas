# Visualization: analysis and design (0.2.x)

[Versión en español](VISUALIZATION.es.md)

## Problem

The layered 2D view shows the call hierarchy well, but in medium files edges pile up between neighboring columns, and understanding **one** function means finding it and following lines across the screen. Hence two additions: a 3D view, which has one more dimension to separate nodes, and a function view, which shows only what concerns one function.

## 3D mode

### Options considered

| Option | For | Against |
| --- | --- | --- |
| A 3D engine or library | Lighting, meshes | Large dependencies to draw boxes and lines |
| `wgpu` with custom shaders | Uses the GPU | Much code; text would need its own solution |
| **CPU projection with `egui::Painter`** | No new dependency, same look as 2D, easy to test | Slower with thousands of edges |

The third was chosen: the graph only needs rectangles, lines and text.

### How it works

- **Layout** (`graph/space.rs`): the x axis is call depth, as in 2D. The nodes of each depth form a wall of rows and columns in the y–z plane, in the order of the 2D layout. It is deterministic. (0.2.0 used a spiral disc, which covered many more nodes: in `examples/library.js`, 22 overlapping pairs in the default view against 2 now.)
- **Camera**: orbits a point (yaw, pitch, distance). Perspective is a division by depth; whatever is behind the camera is dropped. "Fit graph" computes the distance that keeps everything in view and centers the picture.
- **Drawing** (`graph/renderer/space.rs`): back to front (painter's algorithm). Nodes are solid blocks: only the faces turned to the viewer are drawn, lit from above, and the name is projected onto the front or back face glyph by glyph (seen almost edge-on, it turns to face the viewer). Distant things fade and a grid floor gives a depth cue. Blocks have a fixed size in the scene, so zooming scales them and the gaps alike; names too small to read are left out. With a node selected or pointed at, it and its neighbors are drawn on top.
- **Cost**: each node is projected once per frame, edges outside the window are skipped and short curves get fewer segments. Above 1500 edges, background arrowheads are left out and dashes get longer.
- **Controls**: drag to rotate; right button or Shift drag to move; scroll to zoom; drag a node to move it; double click to open its page. No automatic animation. **Angle**, **Front** and **Above** set the camera; there is no straight-down view because the rows of a depth would hide each other. **Focus selection** (F) fits the selected node and its neighbors, in 2D too.

## Function view

(`ui/function_view.rs`)

- A searchable list and a gallery of cards with signature, lines and how many functions call it and are called by it.
- One page per function: neighbor diagram (where things come from and go to), parameters, returns, relationships and **only its own source**.
- Everything navigates: clicking a neighbor opens its page.
- The diagram draws up to 8 neighbors per side; the tables list them all.

## Tests and results

- Unit tests for the camera and layout ("Fit" leaves nothing out, distant things look smaller, panning follows the pointer).
- Headless frames: click and double click on nodes in 2D and 3D, empty or filtered graphs, and every function page of several files.
- Visual review on a virtual display with `examples/library.js`.

Frame time in release builds (one development machine, GPU not included) for a synthetic file of chained functions:

| View | 200 functions | 2000 functions |
| --- | --- | --- |
| 2D | 2 ms | 7 ms |
| 3D | 7 ms | 23 ms |
| Gallery | < 1 ms | 1 ms |
| Most connected function | 5 ms | 48 ms |

Repeat with `cargo test --release --bin codeatlas timing -- --ignored --nocapture`.

Measuring exposed an older problem: the 2D view took 1.5 s per frame with 2000 functions because every very long dashed edge produced thousands of dashes. The number of dashes per edge is now bounded.

## Limits and possible improvements

- In 3D, nodes cover each other at some angles; rotate or select to see them.
- 3D drops to about 40 frames per second with 2000 functions.
- Looking along the call depth axis, the walls line up and hide each other.
- Neither view minimizes edge crossings.
- Later ideas: group by class or object, hide what is more than N steps from the selection, export the graph as an image.
