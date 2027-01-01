//! Graph model, construction and layout (UI independent), plus its renderer.

mod builder;
mod layout;
mod model;
mod renderer;

pub use builder::build;
pub use layout::layout;
pub use model::{CodeGraph, Edge, EdgeKind, Node, NodeCategory};
pub use petgraph;
pub use renderer::{Filters, GraphView, edge_color};
