//! Turns analysis results into a graph.

use std::collections::HashMap;

use petgraph::graph::NodeIndex;

use super::{CodeGraph, Edge, EdgeKind, Node, NodeCategory};
use crate::{
    analyzer::Analysis,
    models::{CallTarget, FlowKind, FunctionKind},
};

/// Function nodes come first: node index equals function id.
pub fn build(analysis: &Analysis) -> CodeGraph {
    let mut graph = CodeGraph::new();
    for function in &analysis.functions {
        graph.add_node(Node {
            name: function.name.clone(),
            category: match function.kind {
                FunctionKind::ClassMethod | FunctionKind::ObjectMethod => NodeCategory::Method,
                FunctionKind::Macro => NodeCategory::Macro,
                _ => NodeCategory::Function,
            },
            parameters: function.parameters.clone(),
            returns: function.returns.iter().map(|r| r.summary.clone()).collect(),
            location: Some(function.location),
            partial: function.partial,
        });
    }

    let mut entry = None;
    // Names the file defines locally are only merged within a single caller.
    let mut externals: HashMap<(Option<NodeIndex>, &str), NodeIndex> = HashMap::new();
    // `(caller, callee)` of every call, if it has a node to show.
    let mut ends = Vec::with_capacity(analysis.calls.len());
    for call in &analysis.calls {
        // Dynamic callees have no name to show.
        if call.target == CallTarget::Unknown(None) {
            ends.push(None);
            continue;
        }
        let source = match call.caller {
            Some(id) => NodeIndex::new(id),
            None => *entry.get_or_insert_with(|| {
                graph.add_node(placeholder(top_level_name(), NodeCategory::EntryPoint))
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
            CallTarget::Unknown(None) => unreachable!("skipped above"),
        };
        ends.push(Some((source, target)));
        graph.add_edge(
            source,
            target,
            Edge {
                kind: EdgeKind::Call,
                variable: None,
                location: call.location,
                confidence: call.confidence,
                reason: call.reason,
            },
        );
    }
    for flow in &analysis.flows {
        let (kind, ends) = match flow.kind {
            FlowKind::Value { producer, consumer } => (
                EdgeKind::DataFlow,
                ends[producer].zip(ends[consumer]).map(|(p, c)| (p.1, c.1)),
            ),
            FlowKind::Parameter { function, consumer } => (
                EdgeKind::DataFlow,
                ends[consumer].map(|c| (NodeIndex::new(function), c.1)),
            ),
            FlowKind::Return { call } => (
                EdgeKind::Return,
                ends[call].map(|(caller, callee)| (callee, caller)),
            ),
        };
        if let Some((source, target)) = ends {
            graph.add_edge(
                source,
                target,
                Edge {
                    kind,
                    variable: flow.variable.clone(),
                    location: flow.location,
                    confidence: flow.confidence,
                    reason: flow.reason,
                },
            );
        }
    }
    graph
}

fn placeholder(name: &str, category: NodeCategory) -> Node {
    Node {
        name: name.to_owned(),
        category,
        parameters: Vec::new(),
        returns: Vec::new(),
        location: None,
        partial: false,
    }
}

/// The name of the node that stands for code outside any function.
pub fn top_level_name() -> &'static str {
    crate::i18n::tr("(top level)", "(nivel superior)")
}
