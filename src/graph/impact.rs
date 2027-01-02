//! Everything that can reach a function through calls.

use std::collections::VecDeque;

use petgraph::{Direction, graph::NodeIndex, visit::EdgeRef};

use super::{CodeGraph, EdgeKind};
use crate::models::Confidence;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reached {
    pub node: NodeIndex,
    /// Calls between this node and the target, on the shortest way.
    pub distance: usize,
}

/// The callers of a function, direct and indirect, nearest first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Impact {
    /// Reach the target through resolved calls only.
    pub certain: Vec<Reached>,
    /// Only reach it through some call that is not resolved.
    pub uncertain: Vec<Reached>,
}

pub fn impact(graph: &CodeGraph, target: NodeIndex) -> Impact {
    let sure = distances(graph, target, true);
    let any = distances(graph, target, false);
    let mut found = Impact::default();
    for node in graph.node_indices().filter(|&n| n != target) {
        let index = node.index();
        if let Some(distance) = sure[index] {
            found.certain.push(Reached { node, distance });
        } else if let Some(distance) = any[index] {
            found.uncertain.push(Reached { node, distance });
        }
    }
    for list in [&mut found.certain, &mut found.uncertain] {
        list.sort_by_key(|r| (r.distance, r.node));
    }
    found
}

/// Breadth first, against the direction of the calls.
fn distances(graph: &CodeGraph, target: NodeIndex, resolved_only: bool) -> Vec<Option<usize>> {
    let mut found = vec![None; graph.node_count()];
    found[target.index()] = Some(0);
    let mut pending = VecDeque::from([(target, 0)]);
    while let Some((node, distance)) = pending.pop_front() {
        for edge in graph.edges_directed(node, Direction::Incoming) {
            let weight = edge.weight();
            if weight.kind != EdgeKind::Call
                || (resolved_only && weight.confidence != Confidence::Resolved)
            {
                continue;
            }
            let caller = edge.source();
            if found[caller.index()].is_none() {
                found[caller.index()] = Some(distance + 1);
                pending.push_back((caller, distance + 1));
            }
        }
    }
    found
}
