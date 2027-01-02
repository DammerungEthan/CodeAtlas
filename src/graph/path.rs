//! How one function reaches another through calls.

use std::collections::VecDeque;

use petgraph::{
    graph::{EdgeIndex, NodeIndex},
    visit::EdgeRef,
};

use super::{CodeGraph, EdgeKind, Trail};
use crate::models::Confidence;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Path {
    /// One call after another, from the start to the end.
    pub calls: Vec<EdgeIndex>,
    /// False when some call in it is not resolved.
    pub certain: bool,
}

/// The shortest chain of resolved calls from `from` to `to` or, when there is
/// none, the shortest through any call.
pub fn path(graph: &CodeGraph, from: NodeIndex, to: NodeIndex) -> Option<Path> {
    [true, false]
        .into_iter()
        .find_map(|certain| shortest(graph, from, to, certain).map(|calls| Path { calls, certain }))
}

impl Path {
    pub fn trail(&self, graph: &CodeGraph) -> Trail {
        let mut trail = Trail::default();
        for &call in &self.calls {
            if let Some((from, to)) = graph.edge_endpoints(call) {
                trail.link(from, to, EdgeKind::Call);
            }
        }
        trail
    }
}

fn shortest(
    graph: &CodeGraph,
    from: NodeIndex,
    to: NodeIndex,
    resolved_only: bool,
) -> Option<Vec<EdgeIndex>> {
    // The call through which each node was first reached.
    let mut by: Vec<Option<EdgeIndex>> = vec![None; graph.node_count()];
    let mut pending = VecDeque::from([from]);
    while let Some(node) = pending.pop_front() {
        // petgraph lists the newest edge first.
        let mut edges: Vec<_> = graph.edges(node).collect();
        edges.reverse();
        for edge in edges {
            let weight = edge.weight();
            let next = edge.target();
            if weight.kind != EdgeKind::Call
                || (resolved_only && weight.confidence != Confidence::Resolved)
                || next == from
                || by[next.index()].is_some()
            {
                continue;
            }
            by[next.index()] = Some(edge.id());
            pending.push_back(next);
        }
    }
    let mut calls = Vec::new();
    let mut at = to;
    while at != from {
        let call = by[at.index()]?;
        calls.push(call);
        at = graph.edge_endpoints(call)?.0;
    }
    calls.reverse();
    (!calls.is_empty()).then_some(calls)
}
