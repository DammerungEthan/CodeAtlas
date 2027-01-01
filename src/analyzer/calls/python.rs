//! Python scope, binding and call collection.

use tree_sitter::Node;

use super::{Binding, Callee, Collector, PendingCall, Sink, SourceLocation};
use crate::analyzer::python;

impl Collector<'_> {
    pub(super) fn enter_python(&mut self, node: Node<'_>, depth: usize, function: Option<usize>) {
        if let Some(scope) = self.python_bodies.remove(&node.id()) {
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
                    self.declare(scope, self.text(name), Binding::Class(node.id()));
                }
                let inner = self.push_scope(depth, None);
                self.open.pop();
                if self.python_classes.contains(&scope) {
                    self.scopes[inner].parent = self.scopes[scope].parent;
                }
                self.python_classes.insert(inner);
                if let Some(body) = node.child_by_field_name("body") {
                    self.python_bodies.insert(body.id(), inner);
                }
            }
            "identifier" if !self.written_nodes.contains(&node.id()) => {
                // Attribute names and keyword labels do not read local variables.
                let is_label = node.parent().is_some_and(|p| {
                    (p.kind() == "attribute" && p.child_by_field_name("attribute") == Some(node))
                        || (p.kind() == "keyword_argument"
                            && p.child_by_field_name("name") == Some(node))
                        || (p.kind() == "type")
                });
                if !is_label {
                    self.reads
                        .push((scope, self.text(node), node.start_position().row + 1));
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
                        && !self.scopes[scope].bindings.contains_key(&self.text(target));
                    for name in python::names(target) {
                        self.written_nodes.insert(name.id());
                        let label = self.text(name);
                        let exists = self.scopes[scope].bindings.contains_key(&label);
                        if is_lambda && target.kind() == "identifier" {
                            // The lambda is bound when visited.
                        } else {
                            if exists {
                                self.assignments.push((scope, label.clone(), None));
                            } else {
                                self.declare(scope, label, Binding::Value);
                            }
                        }
                    }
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
                if self.python_classes.contains(&scope) {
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
                    self.scopes[scope]
                        .bindings
                        .insert(label.clone(), Binding::Ambiguous);
                    let target_scope = if node.kind() == "global_statement" {
                        0
                    } else {
                        self.scopes[scope].parent.unwrap_or(0)
                    };
                    self.assignments.push((target_scope, label, None));
                }
            }
            "import_statement" | "import_from_statement" => {
                let mut cursor = node.walk();
                for name in node.children_by_field_name("name", &mut cursor) {
                    let binding = match name.kind() {
                        "aliased_import" => name.child_by_field_name("alias"),
                        "dotted_name" => name.named_child(0),
                        _ => None,
                    };
                    if let Some(binding) = binding {
                        self.written_nodes.insert(binding.id());
                        self.declare(scope, self.text(binding), Binding::Import);
                    }
                }
            }
            "call" => {
                if let Some(callee) = node.child_by_field_name("function") {
                    let callee = super::unparenthesized(callee);
                    let immediate = (callee.kind() == "lambda").then_some(callee.id());
                    let call = PendingCall {
                        scope,
                        callee: self.python_callee(callee),
                        location: SourceLocation::of(node),
                    };
                    self.call_nodes.insert(node.id(), self.calls.len());
                    self.calls.push((call, immediate));
                }
                if let Some(arguments) = node.child_by_field_name("arguments") {
                    let mut cursor = arguments.walk();
                    for argument in arguments.named_children(&mut cursor) {
                        let value = if argument.kind() == "keyword_argument" {
                            argument.child_by_field_name("value").unwrap_or(argument)
                        } else {
                            argument
                        };
                        let sources = self.sources(value, scope);
                        if !sources.is_empty() {
                            self.sinks.push(Sink {
                                sources,
                                consumer: Some(node.id()),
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
            self.declare(outer, label.clone(), binding);
            if let Some(class) = class {
                self.add_member(class.id(), label.clone(), true, id);
                if !static_method {
                    self.add_member(class.id(), label, false, id);
                }
            }
        } else if node.kind() == "lambda"
            && let Some(name) = python::lambda_binding(node)
        {
            let label = self.text(name);
            if self.scopes[outer].bindings.contains_key(&label) {
                self.assignments.push((outer, label, Some(id)));
            } else {
                self.declare(outer, label, Binding::Function(id));
            }
        }
        let inner = self.push_scope(depth, Some((id, None)));
        self.open.pop();
        if let Some(body) = node.child_by_field_name("body") {
            self.python_bodies.insert(body.id(), inner);
        }
        if self.python_classes.contains(&outer) {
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

    fn python_bind_unknown(&mut self, scope: usize, target: Node<'_>) {
        for name in python::names(target) {
            self.written_nodes.insert(name.id());
            let label = self.text(name);
            if self.scopes[scope].bindings.contains_key(&label) {
                self.assignments.push((scope, label, None));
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
                if object.kind() == "identifier" {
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
