//! Collects calls and resolves names using language-specific scopes.
//!
//! The syntax walk records scopes, bindings and calls; calls are resolved
//! afterwards so that hoisting and later reassignments are taken into account.

use std::collections::{HashMap, HashSet};

use tree_sitter::Node;

use super::{
    SourceLocation,
    data_flow::{Sink, ValueWrite},
    frontend::{Frontend, Redirect, Writes},
    functions,
};
use crate::models::{
    CallSite, CallTarget, Confidence, Flow, FunctionInfo, ParameterUse, ReturnInfo,
};

/// Index of the program scope.
const ROOT: usize = 0;

mod cpp;
mod follow;
mod javascript;
mod python;

pub(super) use cpp::Cpp;
pub(super) use javascript::JavaScript;
pub(super) use python::Python;

#[derive(Clone, Copy)]
pub(super) enum Binding {
    Function(usize),
    /// Object literal or class, identified by its syntax node.
    Object(usize),
    Class(usize),
    /// A method receiver in a Python class.
    Instance(usize, usize),
    ClassReceiver(usize, usize),
    /// Decorators may replace a function at runtime.
    Decorated(usize),
    /// Declared without a value.
    Empty,
    /// Parameter of the given function.
    Parameter(usize),
    /// Any other value.
    Value,
    Import,
    Ambiguous,
}

/// What `this` refers to: a class or object literal, and whether statically.
type This = Option<(usize, bool)>;

pub(super) struct Scope {
    parent: Option<usize>,
    /// Nearest scope that receives `var` declarations.
    var_scope: usize,
    bindings: HashMap<String, Binding>,
    pub(super) function: Option<usize>,
    this: This,
}

struct PendingCall {
    scope: usize,
    position: usize,
    callee: Callee,
    location: SourceLocation,
}

enum Callee {
    Name(String),
    Member {
        object: String,
        property: String,
    },
    ThisMember(String),
    /// A method of the base class: `super.f()` or `super().f()`.
    SuperMember(String),
    /// A dotted path that is never resolved, such as `a.b.c`.
    Path(String),
    Dynamic,
    Cpp(cpp::CppCall),
}

pub(super) struct Collector<'s> {
    source: &'s str,
    pub(super) frontend: &'static dyn Frontend,
    pub(super) scopes: Vec<Scope>,
    python: python::State,
    cpp: cpp::Symbols,
    /// Open scopes as `(syntax depth, scope index)`.
    open: Vec<(usize, usize)>,
    /// `(scope, name, assigned function)` for every reassignment.
    assignments: Vec<(usize, String, Option<usize>)>,
    /// Methods by `(container, name, static)`; `None` marks duplicates.
    members: HashMap<(usize, String, bool), Option<usize>>,
    /// The single named base of a class node: `(scope, position, name)`.
    bases: HashMap<usize, (usize, usize, String)>,
    /// Initial values of variables, by declaring scope and name.
    origins: HashMap<(usize, String), follow::Origin>,
    /// Functions by syntax node, to resolve immediately invoked ones.
    function_nodes: HashMap<usize, usize>,
    calls: Vec<(PendingCall, Option<usize>)>,
    /// Position in `calls` of each call node.
    call_nodes: HashMap<usize, usize>,
    pub(super) values: Vec<ValueWrite>,
    pub(super) sinks: Vec<Sink>,
    pub(super) returns: Vec<(usize, ReturnInfo)>,
    /// Identifier nodes that declare or overwrite a name, so are not reads.
    written_nodes: HashSet<usize>,
    /// `(scope, name, line)` of every identifier read.
    reads: Vec<(usize, String, usize)>,
}

impl<'s> Collector<'s> {
    pub(super) fn new(source: &'s str, frontend: &'static dyn Frontend) -> Self {
        Self {
            source,
            frontend,
            scopes: vec![Scope {
                parent: None,
                var_scope: ROOT,
                bindings: HashMap::new(),
                function: None,
                this: None,
            }],
            python: python::State::default(),
            cpp: cpp::Symbols::default(),
            open: Vec::new(),
            assignments: Vec::new(),
            members: HashMap::new(),
            bases: HashMap::new(),
            origins: HashMap::new(),
            function_nodes: HashMap::new(),
            calls: Vec::new(),
            call_nodes: HashMap::new(),
            values: Vec::new(),
            sinks: Vec::new(),
            returns: Vec::new(),
            written_nodes: HashSet::new(),
            reads: Vec::new(),
        }
    }

    /// Reads the declarations of another source before, or after, the shown one.
    pub(super) fn set_source(&mut self, source: &'s str, header: bool) {
        self.source = source;
        self.cpp.header = header;
        // Node identifiers are only unique within one tree.
        self.written_nodes.clear();
    }

    fn current(&self) -> usize {
        self.open.last().map_or(ROOT, |&(_, scope)| scope)
    }

    /// Visits a node in pre-order. `function` is set when the node is one.
    pub(super) fn enter(&mut self, node: Node<'_>, depth: usize, function: Option<usize>) {
        if !node.is_named() {
            return;
        }
        self.frontend.enter(self, node, depth, function);
    }

    /// Closes the scope opened by the node at `depth`, if any.
    pub(super) fn leave(&mut self, depth: usize) {
        self.frontend.leave(self, depth);
        if self.open.last().is_some_and(|&(open, _)| open == depth) {
            self.open.pop();
        }
    }

    fn push_scope(&mut self, depth: usize, function: Option<(usize, This)>) -> usize {
        let parent = self.current();
        let index = self.scopes.len();
        let outer = &self.scopes[parent];
        let scope = Scope {
            parent: Some(parent),
            var_scope: if function.is_some() {
                index
            } else {
                outer.var_scope
            },
            bindings: HashMap::new(),
            function: function.map(|(id, _)| id).or(outer.function),
            this: function.map_or(outer.this, |(_, this)| this),
        };
        self.scopes.push(scope);
        self.open.push((depth, index));
        index
    }

    fn add_member(&mut self, container: usize, name: String, is_static: bool, id: usize) {
        self.members
            .entry((container, name, is_static))
            .and_modify(|existing| *existing = None)
            .or_insert(Some(id));
    }

    fn declare(&mut self, scope: usize, name: String, binding: Binding) {
        self.scopes[scope]
            .bindings
            .entry(name)
            .and_modify(|existing| *existing = Binding::Ambiguous)
            .or_insert(binding);
    }

    /// Declares every name introduced by a (possibly destructuring) pattern.
    fn declare_pattern(&mut self, scope: usize, pattern: Node<'_>, binding: Binding) {
        let simple = pattern.kind() == "identifier";
        for name in pattern_names(pattern) {
            let binding = match binding {
                Binding::Parameter(_) => binding,
                _ if simple => binding,
                _ => Binding::Value,
            };
            self.written_nodes.insert(name.id());
            self.declare(scope, self.text(name), binding);
        }
    }

    fn reassign_pattern(&mut self, scope: usize, pattern: Node<'_>) {
        for name in pattern_names(pattern) {
            self.written_nodes.insert(name.id());
            self.assignments.push((scope, self.text(name), None));
        }
    }

    /// Records the value given to every name in `pattern`. The names belong to
    /// `target` while `value` is evaluated in `scope`.
    fn value_write(
        &mut self,
        target: usize,
        scope: usize,
        pattern: Node<'_>,
        value: Node<'_>,
        initializer: bool,
    ) {
        if initializer && pattern.kind() == "identifier" {
            self.hold(target, scope, pattern, value);
        }
        for name in pattern_names(pattern) {
            let mut sources = self.sources(value, scope);
            // A destructured name receives only part of the value.
            if pattern.kind() != "identifier" {
                sources.iter_mut().for_each(|source| source.uncertain());
            }
            self.values.push(ValueWrite {
                scope: target,
                name: self.text(name),
                sources,
                position: name.start_byte(),
                initializer,
            });
        }
    }

    pub(super) fn text(&self, node: Node<'_>) -> String {
        functions::text(node, self.source)
    }

    /// Scope that declares `name` as seen from `scope`.
    pub(super) fn lookup(&self, mut scope: usize, name: &str) -> Option<(usize, Binding)> {
        loop {
            match self.frontend.redirect(self, scope, name) {
                Some(Redirect::To(other)) => {
                    scope = other;
                    continue;
                }
                Some(Redirect::Nowhere) => return None,
                None => {}
            }
            if let Some(&binding) = self.scopes[scope].bindings.get(name) {
                return Some((scope, binding));
            }
            scope = self.scopes[scope].parent?;
        }
    }

    /// A syntax error anywhere may hide a declaration that would change what a
    /// name refers to, so `has_errors` rules out certainty for the whole file.
    pub(super) fn finish(
        self,
        has_errors: bool,
        functions: &mut [FunctionInfo],
    ) -> (Vec<CallSite>, Vec<Flow>) {
        // Group reassignments by the binding they modify.
        let mut writes: HashMap<(Option<usize>, &str), Vec<Option<usize>>> = HashMap::new();
        for (scope, name, function) in &self.assignments {
            let declared = self.lookup(*scope, name).map(|(scope, _)| scope);
            writes
                .entry((declared, name.as_str()))
                .or_default()
                .push(*function);
        }

        let calls: Vec<CallSite> = self
            .calls
            .iter()
            .map(|(call, immediate)| {
                let (target, mut confidence) =
                    match immediate.and_then(|node| self.function_nodes.get(&node)) {
                        Some(&id) => (CallTarget::Local(id), Confidence::Resolved),
                        None => self.resolve(call, &writes),
                    };
                if has_errors && confidence == Confidence::Resolved {
                    confidence = Confidence::Partial;
                }
                CallSite {
                    caller: self.scopes[call.scope].function,
                    target,
                    confidence,
                    location: call.location,
                }
            })
            .collect();

        let flows = self.flows(&calls, &self.call_nodes, &writes);
        self.describe(functions);
        (calls, flows)
    }

    /// Fills in the return and parameter details of each function.
    fn describe(&self, functions: &mut [FunctionInfo]) {
        self.frontend.describe(self, functions);
        for (id, info) in &self.returns {
            functions[*id].returns.push(info.clone());
        }
        // Parameters in declaration order, including unused ones.
        let mut declared: Vec<(usize, usize, &str)> = Vec::new();
        for (scope, data) in self.scopes.iter().enumerate() {
            for (name, binding) in &data.bindings {
                if let Binding::Parameter(function)
                | Binding::Instance(_, function)
                | Binding::ClassReceiver(_, function) = binding
                {
                    declared.push((*function, scope, name));
                }
            }
        }
        declared.sort_unstable();
        let mut lines: HashMap<(usize, &str), Vec<usize>> = HashMap::new();
        for (scope, name, line) in &self.reads {
            if let Some((
                found,
                Binding::Parameter(_) | Binding::Instance(_, _) | Binding::ClassReceiver(_, _),
            )) = self.lookup(*scope, name)
            {
                let lines = lines.entry((found, name)).or_default();
                if lines.last() != Some(line) {
                    lines.push(*line);
                }
            }
        }
        for (function, scope, name) in declared {
            functions[function].parameter_uses.push(ParameterUse {
                name: name.to_owned(),
                lines: lines.remove(&(scope, name)).unwrap_or_default(),
            });
        }
    }

    fn resolve(&self, call: &PendingCall, writes: &Writes<'_>) -> (CallTarget, Confidence) {
        let unknown = |name: Option<String>| (CallTarget::Unknown(name), Confidence::Unresolved);
        let external = |name: String| (CallTarget::External(name), Confidence::Unresolved);
        match &call.callee {
            Callee::Name(name) => {
                let found = self.lookup(call.scope, name);
                let declared = found.map(|(scope, _)| scope);
                let written = writes
                    .get(&(declared, name.as_str()))
                    .map_or(&[][..], Vec::as_slice);
                // The single function ever assigned to the name, if that is all.
                let assigned = match written {
                    [Some(id)] => Some(*id),
                    _ => None,
                };
                let frontend = self.frontend;
                let here = (call.scope, call.position);
                if found.is_some_and(|(scope, _)| {
                    frontend.used_too_early(self, scope, here.0, here.1, name)
                }) {
                    return unknown(Some(name.clone()));
                }
                let replaced = found.is_some_and(|(scope, _)| {
                    frontend.may_be_replaced(self, scope, here.0, here.1, name)
                });
                match found.map(|(_, binding)| binding) {
                    Some(Binding::Function(id)) if written.is_empty() && !replaced => {
                        (CallTarget::Local(id), Confidence::Resolved)
                    }
                    Some(Binding::Function(id) | Binding::Decorated(id)) => {
                        (CallTarget::Local(id), Confidence::Partial)
                    }
                    Some(Binding::Empty) | None if let Some(id) = assigned => {
                        (CallTarget::Local(id), Confidence::Partial)
                    }
                    Some(Binding::Value)
                        if let Some(id) =
                            self.through_alias(call.scope, call.position, name, writes) =>
                    {
                        (CallTarget::Local(id), Confidence::Partial)
                    }
                    None | Some(Binding::Import) => external(name.clone()),
                    Some(_) => unknown(Some(name.clone())),
                }
            }
            Callee::Member { object, property } => {
                let label = format!("{object}.{property}");
                let found = self.lookup(call.scope, object);
                if found.is_some_and(|(scope, _)| {
                    let reassigned = self.frontend.reassignment_hides_members()
                        && writes.contains_key(&(Some(scope), object.as_str()));
                    // Such as a Python class before its definition runs.
                    reassigned
                        || self.frontend.used_too_early(
                            self,
                            scope,
                            call.scope,
                            call.position,
                            object,
                        )
                }) {
                    return unknown(Some(label));
                }
                let member = |container, is_static| {
                    self.member(container, property, is_static, label.clone(), writes)
                };
                match found.map(|(_, binding)| binding) {
                    Some(Binding::Object(node) | Binding::Instance(node, _)) => member(node, false),
                    Some(Binding::Class(node) | Binding::ClassReceiver(node, _)) => {
                        member(node, true)
                    }
                    Some(Binding::Value)
                        if let Some(node) =
                            self.instance_class(call.scope, call.position, object, writes) =>
                    {
                        member(node, false)
                    }
                    None | Some(Binding::Import) => external(label),
                    Some(_) => unknown(Some(label)),
                }
            }
            Callee::ThisMember(property) => {
                let label = format!("this.{property}");
                match self.scopes[call.scope].this {
                    Some((container, is_static)) => {
                        self.member(container, property, is_static, label, writes)
                    }
                    None => unknown(Some(label)),
                }
            }
            Callee::SuperMember(property) => {
                let label = format!("super.{property}");
                let base = self.scopes[call.scope].this.and_then(|(class, is_static)| {
                    Some((self.base_class(class, writes)?, is_static))
                });
                match base {
                    Some((class, is_static)) => {
                        self.member(class, property, is_static, label, writes)
                    }
                    None => unknown(Some(label)),
                }
            }
            Callee::Path(path) => external(path.clone()),
            Callee::Dynamic => unknown(None),
            Callee::Cpp(cpp) => self.resolve_cpp(call.scope, cpp, writes),
        }
    }
}

/// Identifiers bound or written by a pattern.
fn pattern_names(pattern: Node<'_>) -> Vec<Node<'_>> {
    let mut names = Vec::new();
    let mut pending = vec![pattern];
    while let Some(node) = pending.pop() {
        match node.kind() {
            "identifier" | "shorthand_property_identifier_pattern" => names.push(node),
            "assignment_pattern" | "object_assignment_pattern" => {
                pending.extend(node.child_by_field_name("left"));
            }
            "pair_pattern" => pending.extend(node.child_by_field_name("value")),
            "object_pattern" | "array_pattern" | "rest_pattern" => {
                let mut cursor = node.walk();
                pending.extend(node.named_children(&mut cursor));
            }
            _ => {}
        }
    }
    names
}

pub(super) fn unparenthesized(mut node: Node<'_>) -> Node<'_> {
    while node.kind() == "parenthesized_expression" {
        let Some(inner) = node.named_child(0) else {
            break;
        };
        node = inner;
    }
    node
}
