//! Graph model, construction and layout (UI independent), plus its renderer.

mod builder;
mod impact;
mod layout;
mod model;
mod neighborhood;
mod order;
mod path;
mod renderer;
mod space;
mod trail;
mod value;

pub use builder::{build, top_level_name};
pub use impact::{Impact, Reached, impact};
pub use layout::layout;
pub use model::{CodeGraph, Edge, EdgeKind, Node, NodeCategory};
pub use neighborhood::{Neighbor, neighbors};
pub use order::reading_order;
pub use path::{Path, path};
pub use petgraph;
pub use renderer::{
    Filters, GraphResponse, GraphStyle, GraphView, Lens, ViewPreset, category_colors, edge_color,
    node_text, set_color_safe,
};
pub use space::{Camera, Vec3, layout3d};
pub use trail::Trail;
pub use value::{Journey, Start, Step, StepKind, follow};
