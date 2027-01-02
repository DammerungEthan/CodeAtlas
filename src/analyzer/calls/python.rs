//! Python scope, binding and call collection.

use std::collections::{HashMap, HashSet};

use tree_sitter::Node;

use super::{Binding, Callee, Collector, PendingCall, Sink, SourceLocation};
use crate::analyzer::data_flow::Consumer;
use crate::analyzer::{
    frontend::{Frontend, Redirect},
    python,
};
use crate::models::{FunctionInfo, Passed};

#[derive(Clone, Copy)]
enum Redirection {
    Global,
    Nonlocal,
}

#[derive(Default)]
pub(super) struct State {
    /// Scopes become active at the body, after default values and bases.
    bodies: HashMap<usize, usize>,
    classes: HashSet<usize>,
    functions: HashSet<usize>,
    redirects: HashMap<usize, HashMap<String, Redirection>>,
    definitions: HashMap<(usize, String), usize>,
    wildcards: HashMap<usize, Vec<usize>>,
    /// Parent label information for the iterative walk.
    parents: Vec<(usize, Option<usize>, bool)>,
}

pub(crate) struct Python;

impl Frontend for Python {
    fn grammar(&self) -> tree_sitter::Language {
        tree_sitter_python::LANGUAGE.into()
    }

    fn extract(&self, node: Node<'_>, source: &str, id: usize) -> Option<FunctionInfo> {
        python::extract(node, source, id)
    }

    fn enter(
        &self,
        collector: &mut Collector<'_>,
        node: Node<'_>,
        depth: usize,
        function: Option<usize>,
    ) {
        collector.enter_python(node, depth, function);
    }

    fn leave(&self, collector: &mut Collector<'_>, depth: usize) {
        if collector
            .python
            .parents
            .last()
            .is_some_and(|(d, _, _)| *d == depth)
        {
            collector.python.parents.pop();
        }
    }

    fn redirect(&self, collector: &Collector<'_>, scope: usize, name: &str) -> Option<Redirect> {
        let redirect = collector.python.redirects.get(&scope)?.get(name)?;
        Some(match redirect {
            Redirection::Global if scope != super::ROOT => Redirect::To(super::ROOT),
            Redirection::Global => Redirect::Nowhere,
            Redirection::Nonlocal => collector
                .python_nonlocal_scope(scope, name)
                .map_or(Redirect::Nowhere, Redirect::To),
        })
    }

    fn used_too_early(
        &self,
        collector: &Collector<'_>,
        declared: usize,
        scope: usize,
        position: usize,
        name: &str,
    ) -> bool {
        declared == scope
            && collector
                .python
                .definitions
                .get(&(declared, name.to_owned()))
                .is_some_and(|&end| position < end)
    }

    fn may_be_replaced(
        &self,
        collector: &Collector<'_>,
        declared: usize,
        scope: usize,
        position: usize,
        name: &str,
    ) -> bool {
        let definition = collector
            .python
            .definitions
            .get(&(declared, name.to_owned()));
        collector
            .python
            .wildcards
            .get(&declared)
            .is_some_and(|imports| {
                imports.iter().any(|&import| {
                    definition.is_none_or(|&end| import > end)
                        && (declared != scope || import < position)
                })
            })
    }

    fn reassignment_hides_members(&self) -> bool {
        true
    }

    fn branches<'t>(&self, node: Node<'t>) -> Option<Vec<Node<'t>>> {
        // `a if test else b`, with the fallback read first.
        (node.kind() == "conditional_expression").then(|| {
            [2, 0]
                .into_iter()
                .filter_map(|i| node.named_child(i))
                .collect()
        })
    }
}

impl Collector<'_> {
    /// Find the nearest enclosing function that actually binds a nonlocal name.
    fn python_nonlocal_scope(&self, scope: usize, name: &str) -> Option<usize> {
        let mut parent = self.scopes[scope].parent;
        while let Some(index) = parent {
            let redirected = self.python_redirected(index, name);
            if self.python.functions.contains(&index)
                && !redirected
                && self.scopes[index].bindings.contains_key(name)
            {
                return Some(index);
            }
            parent = self.scopes[index].parent;
        }
        None
    }

    fn python_redirected(&self, scope: usize, name: &str) -> bool {
        self.python
            .redirects
            .get(&scope)
            .is_some_and(|names| names.contains_key(name))
    }

    pub(super) fn enter_python(&mut self, node: Node<'_>, depth: usize, function: Option<usize>) {
        let is_label = self
            .python
            .parents
            .last()
            .is_some_and(|(_, label, all)| *all || *label == Some(node.id()));
        let label = match node.kind() {
            "attribute" => node.child_by_field_name("attribute").map(|n| n.id()),
            "keyword_argument" => node.child_by_field_name("name").map(|n| n.id()),
            _ => None,
        };
        self.python
            .parents
            .push((depth, label, node.kind() == "type"));
        if let Some(scope) = self.python.bodies.remove(&node.id()) {
            self.open.push((depth, scope));
        }
        let scope = self.current();
        if let Some(id) = function {
            self.python_function(node, depth, id);
            return;
        }
        match node.kind() {
            "class_definition" => {
                if let Some(name) = node.child_by_field_name("name") {
                    self.written_nodes.insert(name.id());
                    let label = self.text(name);
                    if self.python_redirected(scope, &label) {
                        self.assign(scope, label, None, name);
                    } else {
                        self.python
                            .definitions
                            .insert((scope, label.clone()), node.end_byte());
                        self.declare(scope, label, Binding::Class(node.id()));
                    }
                }
                // With several bases the order of lookup is not followed.
                if let Some(bases) = node.child_by_field_name("superclasses")
                    && bases.named_child_count() == 1
                    && let Some(base) = bases.named_child(0)
                    && base.kind() == "identifier"
                {
                    let named = (scope, node.start_byte(), self.text(base));
                    self.bases.insert(node.id(), named);
                }
                let inner = self.push_scope(depth, None);
                self.open.pop();
                if self.python.classes.contains(&scope) {
                    self.scopes[inner].parent = self.scopes[scope].parent;
                }
                self.python.classes.insert(inner);
                if let Some(body) = node.child_by_field_name("body") {
                    self.python.bodies.insert(body.id(), inner);
                }
            }
            "identifier" if !is_label && !self.written_nodes.contains(&node.id()) => {
                self.reads
                    .push((scope, self.text(node), node.start_position().row + 1));
            }
            "case_clause" => {
                for name in python::match_captures(node, self.source) {
                    self.python_bind_unknown(scope, name);
                }
            }
            "return_statement" => {
                let mut cursor = node.walk();
                let value = node
                    .named_children(&mut cursor)
                    .find(|n| n.kind() != "comment");
                if let (Some(function), Some(value)) = (self.scopes[scope].function, value) {
                    self.add_return(function, value, scope);
                }
            }
            "assignment" | "augmented_assignment" | "named_expression" => {
                let named = node.kind() == "named_expression";
                let target = node.child_by_field_name(if named { "name" } else { "left" });
                let value = node.child_by_field_name(if named { "value" } else { "right" });
                if let Some(target) = target {
                    let is_lambda =
                        value.is_some_and(|v| super::unparenthesized(v).kind() == "lambda");
                    let initializer = target.kind() == "identifier"
                        && !self.scopes[scope].bindings.contains_key(&self.text(target))
                        && !self.python_redirected(scope, &self.text(target));
                    for name in python::names(target) {
                        self.written_nodes.insert(name.id());
                        let label = self.text(name);
                        let exists = self.scopes[scope].bindings.contains_key(&label)
                            || self.python_redirected(scope, &label);
                        if is_lambda && target.kind() == "identifier" {
                            // The lambda is bound when visited.
                        } else {
                            if exists {
                                self.assign(scope, label.clone(), None, name);
                            } else {
                                self.declare(scope, label, Binding::Value);
                            }
                        }
                    }
                    self.python_replaced_members(node, scope, target, value);
                    if let Some(value) = value
                        && node.kind() != "augmented_assignment"
                        && !is_lambda
                    {
                        self.python_value_write(scope, target, value, initializer);
                    }
                }
            }
            "list_comprehension"
            | "set_comprehension"
            | "dictionary_comprehension"
            | "generator_expression" => {
                // Comprehension targets do not leak into the enclosing scope.
                let inner = self.push_scope(depth, None);
                if self.python.classes.contains(&scope) {
                    self.scopes[inner].parent = self.scopes[scope].parent;
                }
            }
            "as_pattern" => {
                if let Some(alias) = node.child_by_field_name("alias")
                    && let Some(name) = alias.named_child(0)
                {
                    self.python_bind_unknown(scope, name);
                }
            }
            "delete_statement" => {
                let mut cursor = node.walk();
                for target in node.named_children(&mut cursor) {
                    self.python_bind_unknown(scope, target);
                }
            }
            "for_statement" | "for_in_clause" => {
                if let Some(target) = node.child_by_field_name("left") {
                    self.python_bind_unknown(scope, target);
                }
            }
            "global_statement" | "nonlocal_statement" => {
                // Do not resolve these names as local functions. Their writes may
                // affect a different scope, so keep their targets uncertain.
                let mut cursor = node.walk();
                for name in node
                    .named_children(&mut cursor)
                    .filter(|n| n.kind() == "identifier")
                {
                    self.written_nodes.insert(name.id());
                    let label = self.text(name);
                    // At module level `global` has no effect.
                    if node.kind() == "global_statement" && scope == super::ROOT {
                        continue;
                    }
                    let redirect = if node.kind() == "global_statement" {
                        Redirection::Global
                    } else {
                        Redirection::Nonlocal
                    };
                    self.python
                        .redirects
                        .entry(scope)
                        .or_default()
                        .insert(label, redirect);
                }
            }
            "import_statement" | "import_from_statement" => {
                if node.kind() == "import_from_statement" {
                    let mut cursor = node.walk();
                    if node
                        .named_children(&mut cursor)
                        .any(|n| n.kind() == "wildcard_import")
                    {
                        self.python
                            .wildcards
                            .entry(scope)
                            .or_default()
                            .push(node.end_byte());
                    }
                }
                let mut cursor = node.walk();
                for name in node.children_by_field_name("name", &mut cursor) {
                    let binding = match name.kind() {
                        "aliased_import" => name.child_by_field_name("alias"),
                        "dotted_name" => name.named_child(0),
                        _ => None,
                    };
                    if let Some(binding) = binding {
                        self.written_nodes.insert(binding.id());
                        let label = self.text(binding);
                        if self.python_redirected(scope, &label) {
                            self.assign(scope, label, None, binding);
                        } else {
                            self.declare(scope, label, Binding::Import);
                        }
                    }
                }
            }
            "call" => {
                if let Some(callee) = node.child_by_field_name("function") {
                    let callee = super::unparenthesized(callee);
                    let immediate = (callee.kind() == "lambda").then_some(callee.id());
                    let call = PendingCall {
                        scope,
                        position: node.start_byte(),
                        callee: self.python_callee(callee),
                        location: SourceLocation::of(node),
                    };
                    self.call_nodes.insert(node.id(), self.calls.len());
                    self.calls.push((call, immediate));
                }
                if let Some(arguments) = node.child_by_field_name("arguments") {
                    let mut cursor = arguments.walk();
                    let mut spread = false;
                    let mut position = 0;
                    for argument in arguments.named_children(&mut cursor) {
                        if argument.kind() == "comment" {
                            continue;
                        }
                        spread |= matches!(argument.kind(), "list_splat" | "dictionary_splat");
                        let keyword = argument
                            .child_by_field_name("name")
                            .filter(|_| argument.kind() == "keyword_argument");
                        let passed = match keyword {
                            Some(name) => Passed::Keyword(self.text(name)),
                            None if spread => Passed::Unknown,
                            None => Passed::Position(position),
                        };
                        position += 1;
                        let value = if argument.kind() == "keyword_argument" {
                            argument.child_by_field_name("value").unwrap_or(argument)
                        } else {
                            argument
                        };
                        let sources = self.sources(value, scope);
                        if !sources.is_empty() {
                            self.sinks.push(Sink {
                                sources,
                                consumer: Consumer::Call(node.id(), passed),
                            });
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn python_function(&mut self, node: Node<'_>, depth: usize, id: usize) {
        let outer = self.current();
        self.function_nodes.insert(node.id(), id);
        let class = python::containing_class(node);
        let (static_method, class_method) = python::method_mode(node, self.source);
        if let Some(name) = node.child_by_field_name("name") {
            self.written_nodes.insert(name.id());
            let label = self.text(name);
            let decorated = node
                .parent()
                .is_some_and(|p| p.kind() == "decorated_definition");
            let binding = if decorated && !(static_method || class_method) {
                Binding::Decorated(id)
            } else {
                Binding::Function(id)
            };
            if self.python_redirected(outer, &label) {
                self.assign(outer, label.clone(), Some(id), name);
            } else {
                self.python
                    .definitions
                    .insert((outer, label.clone()), node.end_byte());
                self.declare(outer, label.clone(), binding);
            }
            if let Some(class) = class {
                let property = node
                    .parent()
                    .filter(|p| p.kind() == "decorated_definition")
                    .is_some_and(|p| {
                        let mut cursor = p.walk();
                        p.named_children(&mut cursor)
                            .any(|d| d.kind() == "decorator" && self.text(d).contains("property"))
                    });
                if property {
                    // Calling the name calls what the property gives.
                    self.shadow(class.id(), label.clone(), true);
                    self.shadow(class.id(), label, false);
                } else {
                    self.add_member(class.id(), label.clone(), true, id);
                    if !static_method {
                        self.add_member(class.id(), label, false, id);
                    }
                }
            }
        } else if node.kind() == "lambda"
            && let Some(name) = python::lambda_binding(node)
        {
            let label = self.text(name);
            if self.scopes[outer].bindings.contains_key(&label)
                || self.python_redirected(outer, &label)
            {
                self.assign(outer, label, Some(id), name);
            } else {
                let end = crate::analyzer::functions::owner(node)
                    .map_or(node.end_byte(), |(parent, _)| parent.end_byte());
                self.python.definitions.insert((outer, label.clone()), end);
                self.declare(outer, label, Binding::Function(id));
            }
        }
        // What `super()` refers to.
        let this = class.map(|class| (class.id(), class_method));
        let inner = self.push_scope(depth, Some((id, this)));
        self.open.pop();
        self.python.functions.insert(inner);
        if let Some(body) = node.child_by_field_name("body") {
            self.python.bodies.insert(body.id(), inner);
        }
        if self.python.classes.contains(&outer) {
            // Class namespaces do not enclose function bodies in Python.
            self.scopes[inner].parent = self.scopes[outer].parent;
        }
        if let Some(parameters) = node.child_by_field_name("parameters") {
            let mut cursor = parameters.walk();
            let mut first = true;
            for parameter in parameters.named_children(&mut cursor) {
                let names = python::names(parameter);
                let receiver = first && python::positional_parameter(parameter);
                for name in names {
                    self.written_nodes.insert(name.id());
                    let binding = match (class, receiver, static_method, class_method) {
                        (Some(class), true, false, false) => Binding::Instance(class.id(), id),
                        (Some(class), true, false, true) => Binding::ClassReceiver(class.id(), id),
                        _ => Binding::Parameter(id),
                    };
                    self.declare(inner, self.text(name), binding);
                }
                if parameter.kind() != "comment" {
                    first = false;
                }
            }
        }
        if node.kind() == "lambda"
            && let Some(body) = node.child_by_field_name("body")
        {
            self.add_return(id, body, inner);
        }
    }

    /// `self.go = callback`, or `go = print` in a class body, replace the
    /// method `go`.
    fn python_replaced_members(
        &mut self,
        node: Node<'_>,
        scope: usize,
        target: Node<'_>,
        value: Option<Node<'_>>,
    ) {
        // A bare annotation assigns nothing.
        let Some(value) = value else {
            return;
        };
        let mut cursor = target.walk();
        let targets: Vec<Node<'_>> = match target.kind() {
            "pattern_list" | "tuple_pattern" => target.named_children(&mut cursor).collect(),
            _ => vec![target],
        };
        let value = self.text(value);
        for target in targets {
            if target.kind() == "identifier" {
                // assignment, statement, block, class.
                let class = node
                    .parent()
                    .and_then(|statement| statement.parent())
                    .and_then(|block| block.parent())
                    .filter(|class| class.kind() == "class_definition");
                let name = self.text(target);
                // `go = traced(go)` wraps the method itself.
                let wrapped = value
                    .split(|c: char| !c.is_alphanumeric() && c != '_')
                    .any(|word| word == name);
                if let Some(class) = class
                    && !wrapped
                {
                    self.shadow(class.id(), name.clone(), true);
                    self.shadow(class.id(), name, false);
                }
            } else if target.kind() == "attribute"
                && let Some(object) = target.child_by_field_name("object")
                && object.kind() == "identifier"
                && let Some(attribute) = target.child_by_field_name("attribute")
            {
                let name = self.text(attribute);
                if value.contains(&format!(".{name}")) {
                    continue;
                }
                match self.lookup(scope, &self.text(object)) {
                    Some((_, Binding::Instance(class, _))) => self.shadow(class, name, false),
                    Some((_, Binding::ClassReceiver(class, _))) => {
                        self.shadow(class, name.clone(), true);
                        self.shadow(class, name, false);
                    }
                    _ => {}
                }
            }
        }
    }

    fn python_bind_unknown(&mut self, scope: usize, target: Node<'_>) {
        for name in python::names(target) {
            self.written_nodes.insert(name.id());
            let label = self.text(name);
            if self.scopes[scope].bindings.contains_key(&label)
                || self.python_redirected(scope, &label)
            {
                self.assign(scope, label, None, name);
            } else {
                self.declare(scope, label, Binding::Value);
            }
        }
    }

    fn python_value_write(
        &mut self,
        scope: usize,
        target: Node<'_>,
        value: Node<'_>,
        initializer: bool,
    ) {
        // Reuse the common value-flow recorder for simple names. Complex
        // unpacking is deliberately not followed.
        if target.kind() == "identifier" {
            self.value_write(scope, scope, target, value, initializer);
        }
    }

    fn python_callee(&self, node: Node<'_>) -> Callee {
        match node.kind() {
            "identifier" => Callee::Name(self.text(node)),
            "attribute" => {
                let (Some(object), Some(attribute)) = (
                    node.child_by_field_name("object"),
                    node.child_by_field_name("attribute"),
                ) else {
                    return Callee::Dynamic;
                };
                let is_super = object.kind() == "call"
                    && object
                        .child_by_field_name("function")
                        .is_some_and(|f| f.kind() == "identifier" && self.text(f) == "super")
                    && object
                        .child_by_field_name("arguments")
                        .is_some_and(|a| a.named_child_count() == 0);
                if is_super {
                    Callee::SuperMember(self.text(attribute))
                } else if object.kind() == "identifier" {
                    Callee::Member {
                        object: self.text(object),
                        property: self.text(attribute),
                    }
                } else if object.kind() == "attribute" {
                    Callee::Path(self.text(node))
                } else {
                    Callee::Dynamic
                }
            }
            _ => Callee::Dynamic,
        }
    }
}
