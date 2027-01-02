//! Limited data-flow analysis: where call results and parameters go.
//!
//! Values are followed through variables, aliases, `await`, conditional and
//! logical expressions. Transformed values (`a() + 1`, `data.items`) are not.

use std::collections::{HashMap, HashSet};

use tree_sitter::Node;

use super::{
    SourceLocation,
    calls::{Binding, Collector, unparenthesized},
};
use crate::{
    analyzer::frontend::Writes,
    models::{
        CallSite, CallTarget, Confidence, Flow, FlowKind, Passed, Reason, ReturnInfo, ReturnKind,
        Returned, ReturnedFrom, Why,
    },
};

/// Longest return summary shown, in characters.
const MAX_SUMMARY: usize = 60;
/// Bounds the edges a heavily reassigned variable can produce.
const MAX_ORIGINS: usize = 32;

/// Where the value of an expression may come from.
pub(super) struct Source {
    origin: Origin,
    /// False when the value is only one of several possibilities.
    certain: bool,
}

impl Source {
    pub(super) fn uncertain(&mut self) {
        self.certain = false;
    }
}

enum Origin {
    /// A call, identified by its syntax node.
    Call(usize),
    Variable {
        scope: usize,
        name: String,
        position: usize,
    },
}

/// A declaration initializer or plain assignment.
pub(super) struct ValueWrite {
    pub scope: usize,
    pub name: String,
    pub sources: Vec<Source>,
    pub position: usize,
    pub initializer: bool,
}

/// A place that consumes a value directly.
pub(super) struct Sink {
    pub sources: Vec<Source>,
    pub consumer: Consumer,
}

pub(super) enum Consumer {
    /// The receiving call's syntax node, and the argument.
    Call(usize, Passed),
    /// Returned by this function.
    Return(usize),
}

impl Collector<'_> {
    /// Call results and variables that `expression` may evaluate to.
    pub(super) fn sources(&self, expression: Node<'_>, scope: usize) -> Vec<Source> {
        let mut sources = Vec::new();
        let mut pending = vec![(expression, true)];
        while let Some((node, certain)) = pending.pop() {
            let node = unparenthesized(node);
            if let Some(branches) = self.frontend.branches(node) {
                // Popped from the end, so the first branch is read first.
                pending.extend(branches.into_iter().rev().map(|n| (n, false)));
                continue;
            }
            let origin = match node.kind() {
                "call_expression" | "call" | "new_expression" | "compound_literal_expression" => {
                    Origin::Call(node.id())
                }
                "identifier" | "shorthand_property_identifier" => Origin::Variable {
                    scope,
                    name: self.text(node),
                    position: node.start_byte(),
                },
                "await_expression" | "await" | "co_await_expression" => {
                    pending.extend(node.named_child(0).map(|inner| (inner, certain)));
                    continue;
                }
                "boolean_operator" => {
                    for field in ["right", "left"] {
                        pending.extend(node.child_by_field_name(field).map(|n| (n, false)));
                    }
                    continue;
                }
                "binary_expression"
                    if self.frontend.logical_operators_keep_values() && is_logical(node) =>
                {
                    for field in ["right", "left"] {
                        pending.extend(node.child_by_field_name(field).map(|n| (n, false)));
                    }
                    continue;
                }
                _ => continue,
            };
            sources.push(Source { origin, certain });
        }
        sources
    }

    pub(super) fn add_return(&mut self, function: usize, value: Node<'_>, scope: usize) {
        let value = unparenthesized(value);
        let mut summary = self.text(value);
        if let Some((end, _)) = summary.char_indices().nth(MAX_SUMMARY) {
            summary.truncate(end);
            summary.push('…');
        }
        self.returns.push((
            function,
            ReturnInfo {
                summary,
                kind: return_kind(value),
                location: SourceLocation::of(value),
            },
        ));
        let sources = self.sources(value, scope);
        self.sinks.push(Sink {
            sources,
            consumer: Consumer::Return(function),
        });
    }

    /// Connects values to their consumers. `calls` is in collection order and
    /// `indices` maps a call's syntax node to its position there.
    pub(super) fn flows(
        &self,
        calls: &[CallSite],
        indices: &HashMap<usize, usize>,
        writes: &Writes<'_>,
    ) -> (Vec<Flow>, Vec<Returned>) {
        let mut values: HashMap<(Option<usize>, &str), Vec<&ValueWrite>> = HashMap::new();
        for write in &self.values {
            let declared = self.lookup(write.scope, &write.name).map(|(s, _)| s);
            values
                .entry((declared, write.name.as_str()))
                .or_default()
                .push(write);
        }
        let returns_value: HashSet<usize> = self.returns.iter().map(|(id, _)| *id).collect();

        let mut flows = Vec::new();
        let mut handed_back: Vec<Returned> = Vec::new();
        // Calls whose result is used, each reported once.
        let mut returned = HashSet::new();
        let mut add_return = |node: usize, variable: Option<&str>, flows: &mut Vec<Flow>| {
            let Some(&call) = indices.get(&node) else {
                return;
            };
            let site = &calls[call];
            if let CallTarget::Local(id) = site.target
                && returns_value.contains(&id)
                && returned.insert(call)
            {
                flows.push(Flow {
                    kind: FlowKind::Return { call },
                    parameter: None,
                    argument: None,
                    variable: variable.map(str::to_owned),
                    location: site.location,
                    confidence: site.confidence,
                    reason: site.reason,
                });
            }
        };

        for write in &self.values {
            for source in &write.sources {
                if let Origin::Call(node) = source.origin {
                    add_return(node, Some(&write.name), &mut flows);
                }
            }
        }

        for sink in &self.sinks {
            let (consumer, argument) = match &sink.consumer {
                Consumer::Call(node, argument) => (indices.get(node).copied(), Some(argument)),
                Consumer::Return(function) => {
                    for source in &sink.sources {
                        for (traced, doubt) in self.trace(source, indices, &values, writes) {
                            let (from, doubt) = match traced {
                                Traced::Call(call) => {
                                    (ReturnedFrom::Call(call), calls[call].reason.or(doubt))
                                }
                                Traced::Parameter(owner, name) if owner == *function => {
                                    (ReturnedFrom::Parameter(name), doubt)
                                }
                                // A closure returning an outer parameter.
                                Traced::Parameter(..) => continue,
                            };
                            let returned = Returned {
                                function: *function,
                                from,
                                confidence: confidence(doubt),
                            };
                            if !handed_back.contains(&returned) {
                                handed_back.push(returned);
                            }
                        }
                    }
                    (None, None)
                }
            };
            for source in &sink.sources {
                if let Origin::Call(node) = source.origin {
                    add_return(node, None, &mut flows);
                }
                let Some(consumer) = consumer else {
                    continue;
                };
                let variable = match &source.origin {
                    Origin::Variable { name, .. } => Some(name.clone()),
                    Origin::Call(_) => None,
                };
                let site = &calls[consumer];
                for (kind, doubt) in self.trace(source, indices, &values, writes) {
                    let (kind, parameter, producer) = match kind {
                        Traced::Call(producer) => (
                            FlowKind::Value { producer, consumer },
                            None,
                            calls[producer].reason,
                        ),
                        Traced::Parameter(function, name) => {
                            (FlowKind::Parameter { function, consumer }, Some(name), None)
                        }
                    };
                    // A doubtful call explains more than what follows from it.
                    let reason = producer.or(site.reason).or(doubt);
                    flows.push(Flow {
                        kind,
                        parameter,
                        argument: argument.cloned(),
                        variable: variable.clone(),
                        location: site.location,
                        confidence: confidence(reason),
                        reason,
                    });
                }
            }
        }
        flows.sort_by_key(|flow| (flow.location.start_line, flow.location.start_column));
        (flows, handed_back)
    }

    /// Follows a value back through variables to calls and parameters.
    fn trace(
        &self,
        source: &Source,
        indices: &HashMap<usize, usize>,
        values: &HashMap<(Option<usize>, &str), Vec<&ValueWrite>>,
        writes: &Writes<'_>,
    ) -> Vec<(Traced, Option<Reason>)> {
        let mut found = Vec::new();
        let mut visited = HashSet::new();
        let several = |certain: bool| (!certain).then(|| Why::OneOfSeveralValues.into());
        let mut pending = vec![(source, several(source.certain))];
        while let Some((source, doubt)) = pending.pop() {
            if found.len() >= MAX_ORIGINS {
                break;
            }
            let (scope, name, position) = match &source.origin {
                Origin::Call(node) => {
                    if let Some(&call) = indices.get(node) {
                        found.push((Traced::Call(call), doubt));
                    }
                    continue;
                }
                Origin::Variable {
                    scope,
                    name,
                    position,
                } => (*scope, name.as_str(), *position),
            };
            let Some((declared, binding)) = self.lookup(scope, name) else {
                // Globals assigned without a declaration are not followed.
                continue;
            };
            if !visited.insert((declared, name)) {
                continue;
            }
            let key = (Some(declared), name);
            let candidates = values.get(&key).map_or(&[][..], Vec::as_slice);
            let initializers = candidates.iter().filter(|w| w.initializer).count();
            let reassigned = writes.get(&key).map_or(&[][..], Vec::as_slice);
            let write_count = initializers + reassigned.len();
            let rewritten = Reason {
                why: Why::SeveralWrites,
                line: reassigned.first().and_then(|&(_, line)| line),
            };

            if let Binding::Parameter(function)
            | Binding::Instance(_, function)
            | Binding::ClassReceiver(_, function) = binding
            {
                let changed = (write_count > 0).then_some(rewritten);
                let traced = Traced::Parameter(function, name.to_owned());
                found.push((traced, doubt.or(changed)));
            }
            let use_function = self.scopes[scope].function;
            for write in candidates {
                // Inside one function a later write cannot reach an earlier use
                // (loops aside). Across functions the order is unknown.
                if self.scopes[write.scope].function == use_function && write.position > position {
                    continue;
                }
                let sole = write.initializer && write_count == 1;
                for source in &write.sources {
                    let doubt = doubt
                        .or_else(|| several(source.certain))
                        .or_else(|| (!sole).then_some(rewritten));
                    pending.push((source, doubt));
                }
            }
        }
        found
    }
}

enum Traced {
    Call(usize),
    Parameter(usize, String),
}

fn confidence(doubt: Option<Reason>) -> Confidence {
    if doubt.is_none() {
        Confidence::Resolved
    } else {
        Confidence::Partial
    }
}

fn is_logical(node: Node<'_>) -> bool {
    node.child_by_field_name("operator")
        .is_some_and(|op| matches!(op.kind(), "||" | "&&" | "??"))
}

fn return_kind(value: Node<'_>) -> ReturnKind {
    match value.kind() {
        "number"
        | "integer"
        | "float"
        | "string"
        | "true"
        | "false"
        | "null"
        | "none"
        | "undefined"
        | "regex"
        | "number_literal"
        | "string_literal"
        | "char_literal"
        | "raw_string_literal"
        | "concatenated_string" => ReturnKind::Literal,
        "identifier" => ReturnKind::Identifier,
        "binary_expression" | "binary_operator" | "boolean_operator" => ReturnKind::Binary,
        "call_expression" | "call" => ReturnKind::Call,
        "await_expression" | "await" | "co_await_expression" => {
            value.named_child(0).map_or(ReturnKind::Other, return_kind)
        }
        "ternary_expression" | "conditional_expression" => ReturnKind::Conditional,
        _ => ReturnKind::Other,
    }
}
