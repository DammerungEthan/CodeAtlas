//! Deterministic layered layout: callers to the left of their callees.

use petgraph::visit::EdgeRef;

use super::{CodeGraph, EdgeKind};

pub const COLUMN_SPACING: f32 = 270.0;
pub const ROW_SPACING: f32 = 80.0;
/// Taller layers wrap into further columns.
const MAX_ROWS: usize = 12;

/// Center of every node, indexed by node index.
pub fn layout(graph: &CodeGraph) -> Vec<(f32, f32)> {
    let count = graph.node_count();
    let mut callees: Vec<Vec<usize>> = vec![Vec::new(); count];
    let mut called = vec![false; count];
    for edge in graph.edge_references() {
        let (from, to) = (edge.source().index(), edge.target().index());
        if edge.weight().kind == EdgeKind::Call && from != to {
            callees[from].push(to);
            called[to] = true;
        }
    }
    for list in &mut callees {
        list.sort_unstable();
        list.dedup();
    }

    // Depth-first search that drops the edges closing a cycle.
    let mut state = vec![0u8; count]; // 0 new, 1 on the stack, 2 done
    let mut order = Vec::with_capacity(count);
    let mut forward: Vec<Vec<usize>> = vec![Vec::new(); count];
    let roots = (0..count)
        .filter(|&n| !called[n])
        .chain((0..count).filter(|&n| called[n]));
    for root in roots {
        if state[root] != 0 {
            continue;
        }
        state[root] = 1;
        let mut stack = vec![(root, 0)];
        while let Some((node, next)) = stack.pop() {
            let Some(&child) = callees[node].get(next) else {
                state[node] = 2;
                order.push(node);
                continue;
            };
            stack.push((node, next + 1));
            if state[child] != 1 {
                forward[node].push(child);
            }
            if state[child] == 0 {
                state[child] = 1;
                stack.push((child, 0));
            }
        }
    }

    // Longest path from a root decides the layer.
    let mut layer = vec![0usize; count];
    let mut parents: Vec<Vec<usize>> = vec![Vec::new(); count];
    for &node in order.iter().rev() {
        for &child in &forward[node] {
            layer[child] = layer[child].max(layer[node] + 1);
            parents[child].push(node);
        }
    }
    let layers = layer.iter().max().map_or(0, |max| max + 1);
    let mut members: Vec<Vec<usize>> = vec![Vec::new(); layers];
    for node in 0..count {
        members[layer[node]].push(node);
    }

    let mut positions = vec![(0.0, 0.0); count];
    let mut column = 0usize;
    for mut nodes in members {
        // Keep children near their parents to reduce crossings.
        let height = |n: &usize| {
            let total: f32 = parents[*n].iter().map(|&p| positions[p].1).sum();
            total / parents[*n].len().max(1) as f32
        };
        nodes.sort_by(|a, b| height(a).total_cmp(&height(b)));
        for chunk in nodes.chunks(MAX_ROWS) {
            let top = (chunk.len() - 1) as f32 * ROW_SPACING / 2.0;
            for (row, &node) in chunk.iter().enumerate() {
                positions[node] = (
                    column as f32 * COLUMN_SPACING,
                    row as f32 * ROW_SPACING - top,
                );
            }
            column += 1;
        }
    }
    positions
}
