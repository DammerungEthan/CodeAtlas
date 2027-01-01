//! Graph model, construction and layout (UI independent), plus its renderer.

mod builder;
mod layout;
mod model;
mod neighborhood;
mod renderer;
mod space;

pub use builder::{build, top_level_name};
pub use layout::layout;
pub use model::{CodeGraph, Edge, EdgeKind, Node, NodeCategory};
pub use neighborhood::{Neighbor, neighbors};
pub use petgraph;
pub use renderer::{
    Filters, GraphResponse, GraphStyle, GraphView, ViewPreset, category_colors, edge_color,
    node_text, set_color_safe,
};
pub use space::{Camera, Vec3, layout3d};
