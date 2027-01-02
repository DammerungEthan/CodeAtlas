//! An order in which to read the functions of a file.

use petgraph::{Direction, graph::NodeIndex, visit::EdgeRef};

use super::{CodeGraph, EdgeKind, NodeCategory};

/// Every function of the file once, following the calls from the entry points,
/// then from the functions nothing calls. With `callers_first` a function comes
/// before what it calls; otherwise after it. Recursion is cut where it closes.
pub fn reading_order(graph: &CodeGraph, callers_first: bool) -> Vec<NodeIndex> {
    let called = |node: NodeIndex| {
        graph
            .edges_directed(node, Direction::Incoming)
            .any(|e| e.weight().kind == EdgeKind::Call && e.source() != node)
    };
    let mut roots: Vec<_> = graph.node_indices().collect();
    roots.sort_by_key(|&n| {
        let rank = match graph[n].category {
            NodeCategory::EntryPoint => 0,
            _ if !called(n) => 1,
            _ => 2,
        };
        (rank, n)
    });

    let (mut order, starters) = depth_first(graph, &roots, callers_first);
    if callers_first {
        // Reading backwards puts a caller before what it calls, and the last
        // root walked first: walk the same trees the other way round.
        let reversed: Vec<_> = starters.into_iter().rev().collect();
        order = depth_first(graph, &reversed, callers_first).0;
        order.reverse();
    }
    // Only what has code to read.
    order.retain(|&n| graph[n].location.is_some());
    order
}

/// Every node after those it calls, and the roots that led to new ones.
fn depth_first(
    graph: &CodeGraph,
    roots: &[NodeIndex],
    callers_first: bool,
) -> (Vec<NodeIndex>, Vec<NodeIndex>) {
    let mut seen = vec![false; graph.node_count()];
    let mut order = Vec::new();
    let mut starters = Vec::new();
    for &root in roots {
        if !seen[root.index()] {
            starters.push(root);
        }
        // Depth first; a node is done once everything it calls is.
        let mut pending = vec![(root, false)];
        while let Some((node, done)) = pending.pop() {
            if done {
                order.push(node);
                continue;
            }
            if std::mem::replace(&mut seen[node.index()], true) {
                continue;
            }
            pending.push((node, true));
            // Newest edge first, so the first call ends up on top.
            let mut calls: Vec<_> = graph
                .edges(node)
                .filter(|e| e.weight().kind == EdgeKind::Call)
                .map(|e| (e.weight().location, e.target()))
                .collect();
            calls.sort_by_key(|(at, _)| (at.start_line, at.start_column));
            if !callers_first {
                calls.reverse();
            }
            pending.extend(calls.into_iter().map(|(_, target)| (target, false)));
        }
    }
    (order, starters)
}
