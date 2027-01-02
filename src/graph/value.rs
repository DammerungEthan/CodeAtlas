//! Where a parameter or a result travels.
//!
//! A value is followed into the parameter that receives it and back out of the
//! calls that return it. It stops where the receiving parameter is not known.

use std::collections::{HashSet, VecDeque};

use petgraph::{graph::NodeIndex, visit::EdgeRef};

use super::{CodeGraph, EdgeKind, NodeCategory, Trail};
use crate::{
    analyzer::{Analysis, SourceLocation},
    models::{CallTarget, Confidence, FlowKind, FunctionKind, Passed, ReturnedFrom},
};

/// What is being followed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Start {
    Parameter { function: usize, name: String },
    Result { function: usize },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepKind {
    /// Passed as an argument and received by a known parameter.
    Into,
    /// Returned to a caller.
    Back,
    /// Passed somewhere it cannot be followed into.
    Lost,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub kind: StepKind,
    pub from: NodeIndex,
    pub to: NodeIndex,
    /// The receiving parameter, for [`StepKind::Into`].
    pub parameter: Option<String>,
    pub location: SourceLocation,
    /// `Resolved` only if this step and all before it are.
    pub confidence: Confidence,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Journey {
    /// Nearest to the start first.
    pub steps: Vec<Step>,
    pub trail: Trail,
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum Carried {
    /// A parameter, and the call it was filled by, if known.
    Parameter(usize, String, Option<usize>),
    Result(usize),
}

pub fn follow(analysis: &Analysis, graph: &CodeGraph, start: &Start) -> Journey {
    let mut walk = Walk {
        analysis,
        graph,
        ends: ends(analysis, graph),
        journey: Journey::default(),
        pending: VecDeque::new(),
        seen: HashSet::new(),
    };
    match start {
        Start::Parameter { function, name } => {
            walk.journey.trail.node(NodeIndex::new(*function));
            let carried = Carried::Parameter(*function, name.clone(), None);
            walk.add(carried, true);
        }
        Start::Result { function } => {
            walk.journey.trail.node(NodeIndex::new(*function));
            walk.results_of(*function, true);
        }
    }
    walk.run();
    walk.journey
}

/// The nodes each call goes between.
fn ends(analysis: &Analysis, graph: &CodeGraph) -> Vec<Option<(NodeIndex, NodeIndex)>> {
    let entry = graph
        .node_indices()
        .find(|&n| graph[n].category == NodeCategory::EntryPoint);
    analysis
        .calls
        .iter()
        .map(|call| {
            let source = call.caller.map(NodeIndex::new).or(entry)?;
            graph
                .edges(source)
                .find(|e| e.weight().kind == EdgeKind::Call && e.weight().location == call.location)
                .map(|e| (source, e.target()))
        })
        .collect()
}

struct Walk<'a> {
    analysis: &'a Analysis,
    graph: &'a CodeGraph,
    ends: Vec<Option<(NodeIndex, NodeIndex)>>,
    journey: Journey,
    pending: VecDeque<(Carried, bool)>,
    seen: HashSet<Carried>,
}

impl Walk<'_> {
    fn add(&mut self, carried: Carried, certain: bool) {
        if self.seen.insert(carried.clone()) {
            self.pending.push_back((carried, certain));
        }
    }

    /// The results of every call to a function.
    fn results_of(&mut self, function: usize, certain: bool) {
        for (index, call) in self.analysis.calls.iter().enumerate() {
            if call.target == CallTarget::Local(function) {
                let sure = certain && call.confidence == Confidence::Resolved;
                self.add(Carried::Result(index), sure);
            }
        }
    }

    fn run(&mut self) {
        let analysis = self.analysis;
        while let Some((carried, certain)) = self.pending.pop_front() {
            match carried {
                Carried::Parameter(function, name, filled_by) => {
                    for flow in &analysis.flows {
                        if let FlowKind::Parameter {
                            function: owner,
                            consumer,
                        } = flow.kind
                            && owner == function
                            && flow.parameter.as_ref() == Some(&name)
                        {
                            let sure = certain && flow.confidence == Confidence::Resolved;
                            self.pass(
                                NodeIndex::new(function),
                                consumer,
                                flow.argument.as_ref(),
                                sure,
                            );
                        }
                    }
                    for returned in &analysis.returned {
                        if returned.function != function
                            || returned.from != ReturnedFrom::Parameter(name.clone())
                        {
                            continue;
                        }
                        let sure = certain && returned.confidence == Confidence::Resolved;
                        match filled_by {
                            // Back out through the call that brought it in.
                            Some(call) => self.add(Carried::Result(call), sure),
                            None => self.results_of(function, sure),
                        }
                    }
                }
                Carried::Result(call) => self.result(call, certain),
            }
        }
    }

    /// Where the result of one call goes.
    fn result(&mut self, call: usize, certain: bool) {
        let analysis = self.analysis;
        let Some((caller, callee)) = self.ends[call] else {
            return;
        };
        for flow in &analysis.flows {
            let sure = certain && flow.confidence == Confidence::Resolved;
            match flow.kind {
                FlowKind::Return { call: used } if used == call => {
                    self.journey.trail.link(callee, caller, EdgeKind::Return);
                    self.journey.steps.push(Step {
                        kind: StepKind::Back,
                        from: callee,
                        to: caller,
                        parameter: None,
                        location: flow.location,
                        confidence: confidence(sure),
                    });
                }
                FlowKind::Value { producer, consumer } if producer == call => {
                    self.pass(callee, consumer, flow.argument.as_ref(), sure);
                }
                _ => {}
            }
        }
        for returned in &analysis.returned {
            if returned.from == ReturnedFrom::Call(call) {
                let sure = certain && returned.confidence == Confidence::Resolved;
                self.results_of(returned.function, sure);
            }
        }
    }

    /// A value leaving `from` as an argument of the call `consumer`.
    fn pass(&mut self, from: NodeIndex, consumer: usize, argument: Option<&Passed>, certain: bool) {
        let Some((_, to)) = self.ends[consumer] else {
            return;
        };
        let site = &self.analysis.calls[consumer];
        let received = match site.target {
            CallTarget::Local(id) => argument
                .and_then(|argument| receiver(self.analysis, id, argument))
                .map(|name| (id, name)),
            _ => None,
        };
        let sure = certain && site.confidence == Confidence::Resolved;
        let step = Step {
            kind: match received {
                Some(_) => StepKind::Into,
                None => StepKind::Lost,
            },
            from,
            to,
            parameter: received.as_ref().map(|(_, name)| name.clone()),
            location: site.location,
            confidence: confidence(sure),
        };
        self.journey.trail.link(from, to, EdgeKind::DataFlow);
        if !self.journey.steps.contains(&step) {
            self.journey.steps.push(step);
        }
        if let Some((id, name)) = received {
            debug_assert_eq!(self.graph[to].name, self.analysis.functions[id].name);
            self.add(Carried::Parameter(id, name, Some(consumer)), sure);
        }
    }
}

fn confidence(certain: bool) -> Confidence {
    if certain {
        Confidence::Resolved
    } else {
        Confidence::Partial
    }
}

/// The parameter of a function that an argument fills, when it is a plain one.
fn receiver(analysis: &Analysis, function: usize, argument: &Passed) -> Option<String> {
    let info = &analysis.functions[function];
    // Names the function really declares; patterns and types are left out.
    let declared = |written: &str| {
        plain_name(written).filter(|name| info.parameter_uses.iter().any(|p| p.name == *name))
    };
    let mut parameters = info.parameters.iter().map(String::as_str).peekable();
    // Python passes `self` and `cls` on its own.
    if info.kind == FunctionKind::ClassMethod
        && parameters
            .peek()
            .is_some_and(|first| matches!(plain_name(first).as_deref(), Some("self" | "cls")))
    {
        parameters.next();
    }
    match argument {
        Passed::Keyword(keyword) => parameters.filter_map(declared).find(|name| name == keyword),
        Passed::Position(position) => {
            let mut at = 0;
            for written in parameters {
                // Python's markers are not parameters; what follows `*` is
                // only filled by name.
                if written == "/" {
                    continue;
                }
                if written.starts_with('*') || written.starts_with("...") {
                    return None;
                }
                if at == *position {
                    return declared(written);
                }
                at += 1;
            }
            None
        }
        Passed::Unknown => None,
    }
}

/// The name in `x`, `x = 1`, `x: int` or `const T& x`.
fn plain_name(written: &str) -> Option<String> {
    let bytes = written.as_bytes();
    // A default, or an annotation; `::` is part of a C++ type.
    let end = (0..bytes.len())
        .find(|&i| {
            bytes[i] == b'='
                || (bytes[i] == b':'
                    && bytes.get(i + 1) != Some(&b':')
                    && (i == 0 || bytes[i - 1] != b':'))
        })
        .unwrap_or(bytes.len());
    let head = written[..end].trim_end().trim_end_matches("[]");
    let is_name = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
    let start = head
        .char_indices()
        .rev()
        .take_while(|&(_, c)| is_name(c))
        .last()?
        .0;
    Some(head[start..].to_owned())
}
