//! The direct neighbors of one node, merged per neighbor.

use petgraph::{Direction, graph::NodeIndex, visit::EdgeRef};

use super::{CodeGraph, EdgeKind};
use crate::models::Confidence;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Neighbor {
    pub node: NodeIndex,
    /// Kinds of edge to or from this neighbor, without repetition.
    pub kinds: Vec<EdgeKind>,
    /// At least one of those edges is resolved.
    pub resolved: bool,
    /// First line where one of them happens.
    pub line: usize,
}

/// Neighbors in one direction, ordered by first appearance in the source.
pub fn neighbors(graph: &CodeGraph, node: NodeIndex, direction: Direction) -> Vec<Neighbor> {
    let mut edges: Vec<_> = graph.edges_directed(node, direction).collect();
    edges.sort_by_key(|e| {
        let at = e.weight().location;
        (at.start_line, at.start_column, e.id())
    });
    let mut found: Vec<Neighbor> = Vec::new();
    for edge in edges {
        let other = match direction {
            Direction::Incoming => edge.source(),
            Direction::Outgoing => edge.target(),
        };
        let weight = edge.weight();
        let index = found
            .iter()
            .position(|n| n.node == other)
            .unwrap_or_else(|| {
                found.push(Neighbor {
                    node: other,
                    kinds: Vec::new(),
                    resolved: false,
                    line: weight.location.start_line,
                });
                found.len() - 1
            });
        let neighbor = &mut found[index];
        if !neighbor.kinds.contains(&weight.kind) {
            neighbor.kinds.push(weight.kind);
        }
        neighbor.resolved |= weight.confidence == Confidence::Resolved;
    }
    found
}
