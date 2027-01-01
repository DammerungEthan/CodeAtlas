//! UI-independent graph model and construction.

mod builder;
mod model;

pub use builder::build;
pub use model::{CodeGraph, Edge, EdgeKind, Node, NodeCategory};
pub use petgraph;
