//! Turns analysis results into a graph.

use std::collections::HashMap;

use petgraph::graph::NodeIndex;

use super::{CodeGraph, Edge, EdgeKind, Node, NodeCategory};
use crate::{
    analyzer::Analysis,
    models::{CallTarget, FunctionKind},
};

/// Function nodes come first: node index equals function id.
pub fn build(analysis: &Analysis) -> CodeGraph {
    let mut graph = CodeGraph::new();
    for function in &analysis.functions {
        graph.add_node(Node {
            name: function.name.clone(),
            category: match function.kind {
                FunctionKind::ClassMethod | FunctionKind::ObjectMethod => NodeCategory::Method,
                _ => NodeCategory::Function,
            },
            parameters: function.parameters.clone(),
            location: Some(function.location),
            partial: function.partial,
        });
    }

    let mut entry = None;
    // Names the file defines locally are only merged within a single caller.
    let mut externals: HashMap<(Option<NodeIndex>, &str), NodeIndex> = HashMap::new();
    for call in &analysis.calls {
        // Dynamic callees have no name to show.
        if call.target == CallTarget::Unknown(None) {
            continue;
        }
        let source = match call.caller {
            Some(id) => NodeIndex::new(id),
            None => *entry.get_or_insert_with(|| {
                graph.add_node(placeholder("(top level)", NodeCategory::EntryPoint))
            }),
        };
        let target = match &call.target {
            CallTarget::Local(id) => NodeIndex::new(*id),
            CallTarget::External(name) => *externals
                .entry((None, name))
                .or_insert_with(|| graph.add_node(placeholder(name, NodeCategory::External))),
            CallTarget::Unknown(Some(name)) => *externals
                .entry((Some(source), name))
                .or_insert_with(|| graph.add_node(placeholder(name, NodeCategory::External))),
            CallTarget::Unknown(None) => continue,
        };
        graph.add_edge(
            source,
            target,
            Edge {
                kind: EdgeKind::Call,
                location: call.location,
                confidence: call.confidence,
            },
        );
    }
    graph
}

fn placeholder(name: &str, category: NodeCategory) -> Node {
    Node {
        name: name.to_owned(),
        category,
        parameters: Vec::new(),
        location: None,
        partial: false,
    }
}
