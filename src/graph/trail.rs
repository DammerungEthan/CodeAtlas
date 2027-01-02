//! The part of a graph that answers a question, to be highlighted.

use petgraph::graph::NodeIndex;

use super::EdgeKind;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Trail {
    pub nodes: Vec<NodeIndex>,
    /// `(from, to, kind)`: every edge of that kind between the two.
    pub links: Vec<(NodeIndex, NodeIndex, EdgeKind)>,
}

impl Trail {
    pub(super) fn node(&mut self, node: NodeIndex) {
        if !self.nodes.contains(&node) {
            self.nodes.push(node);
        }
    }

    pub(super) fn link(&mut self, from: NodeIndex, to: NodeIndex, kind: EdgeKind) {
        self.node(from);
        self.node(to);
        if !self.links.contains(&(from, to, kind)) {
            self.links.push((from, to, kind));
        }
    }
}
