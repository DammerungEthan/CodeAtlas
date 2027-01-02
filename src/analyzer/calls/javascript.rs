//! JavaScript scope, binding and call collection.

use tree_sitter::Node;

use super::{
    Binding, Callee, Collector, PendingCall, ROOT, Sink, SourceLocation, This, unparenthesized,
};
use crate::analyzer::data_flow::Consumer;
use crate::analyzer::{frontend::Frontend, functions};
use crate::models::{FunctionInfo, Passed};

pub(crate) struct JavaScript;

impl Frontend for JavaScript {
    fn grammar(&self) -> tree_sitter::Language {
        tree_sitter_javascript::LANGUAGE.into()
    }

    fn extract(&self, node: Node<'_>, source: &str, id: usize) -> Option<FunctionInfo> {
        functions::extract(node, source, id)
    }

    fn enter(
        &self,
        collector: &mut Collector<'_>,
        node: Node<'_>,
        depth: usize,
        function: Option<usize>,
    ) {
        collector.enter_javascript(node, depth, function);
    }

    fn branches<'t>(&self, node: Node<'t>) -> Option<Vec<Node<'t>>> {
        (node.kind() == "ternary_expression").then(|| {
            ["consequence", "alternative"]
                .into_iter()
                .filter_map(|field| node.child_by_field_name(field))
                .collect()
        })
    }
}

impl Collector<'_> {
    fn enter_javascript(&mut self, node: Node<'_>, depth: usize, function: Option<usize>) {
        let scope = self.current();
        if let Some(id) = function {
            self.enter_function(node, depth, id);
            return;
        }
        match node.kind() {
            "identifier" | "shorthand_property_identifier"
                if !self.written_nodes.contains(&node.id()) =>
            {
                let line = node.start_position().row + 1;
                self.reads.push((scope, self.text(node), line));
            }
            "return_statement" => {
                let mut cursor = node.walk();
                let value = node
                    .named_children(&mut cursor)
                    .find(|child| child.kind() != "comment");
                if let (Some(function), Some(value)) = (self.scopes[scope].function, value) {
                    self.add_return(function, value, scope);
                }
            }
            "statement_block" | "for_statement" | "switch_body" => {
                self.push_scope(depth, None);
            }
            "for_in_statement" => {
                let inner = self.push_scope(depth, None);
                if let Some(left) = node.child_by_field_name("left") {
                    match node.child_by_field_name("kind") {
                        Some(kind) if kind.kind() == "var" => {
                            self.declare_pattern(self.scopes[inner].var_scope, left, Binding::Value)
                        }
                        Some(_) => self.declare_pattern(inner, left, Binding::Value),
                        None => self.reassign_pattern(inner, left),
                    }
                }
            }
            "catch_clause" => {
                let inner = self.push_scope(depth, None);
                if let Some(parameter) = node.child_by_field_name("parameter") {
                    self.declare_pattern(inner, parameter, Binding::Value);
                }
            }
            "variable_declarator" => self.declarator(node, scope),
            "class" => self.record_base(node, scope),
            "class_declaration" => {
                self.record_base(node, scope);
                if let Some(name) = node.child_by_field_name("name") {
                    self.declare(scope, self.text(name), Binding::Class(node.id()));
                }
            }
            "import_specifier" => {
                let name = node
                    .child_by_field_name("alias")
                    .or_else(|| node.child_by_field_name("name"));
                if let Some(name) = name {
                    self.declare(ROOT, self.text(name), Binding::Import);
                }
            }
            "import_clause" | "namespace_import" => {
                let mut cursor = node.walk();
                for child in node.named_children(&mut cursor) {
                    if child.kind() == "identifier" {
                        self.declare(ROOT, self.text(child), Binding::Import);
                    }
                }
            }
            "assignment_expression" | "augmented_assignment_expression" => {
                let assigns_function = node
                    .child_by_field_name("right")
                    .is_some_and(|right| is_function(unparenthesized(right)));
                // Functions record their own assignment with their id.
                if let Some(left) = node.child_by_field_name("left")
                    && !(assigns_function && node.kind() == "assignment_expression")
                {
                    self.reassign_pattern(scope, left);
                }
                // `this.go = callback` replaces the method `go`.
                if let Some((container, is_static)) = self.scopes[scope].this
                    && let Some(left) = node.child_by_field_name("left")
                    && left.kind() == "member_expression"
                    && left
                        .child_by_field_name("object")
                        .is_some_and(|object| object.kind() == "this")
                    && let Some(property) = left.child_by_field_name("property")
                {
                    let name = self.text(property);
                    let kept = node
                        .child_by_field_name("right")
                        .is_some_and(|right| self.text(right).contains(&format!(".{name}")));
                    if !kept {
                        self.shadow(container, name, is_static);
                    }
                }
                if node.kind() == "assignment_expression"
                    && let Some(left) = node.child_by_field_name("left")
                    && let Some(right) = node.child_by_field_name("right")
                {
                    self.value_write(scope, scope, left, right, false);
                }
            }
            "field_definition" => {
                if let (Some(class), Some(property), Some(value)) = (
                    node.parent().and_then(|body| body.parent()),
                    node.child_by_field_name("property"),
                    node.child_by_field_name("value"),
                ) && !is_function(unparenthesized(value))
                {
                    let name = self.text(property);
                    // `go = this.go.bind(this)` keeps the method.
                    if !self.text(value).contains(&format!(".{name}")) {
                        self.shadow(class.id(), name, has_token(node, "static"));
                    }
                }
            }
            "update_expression" => {
                if let Some(argument) = node.child_by_field_name("argument") {
                    self.reassign_pattern(scope, argument);
                }
            }
            "call_expression" => {
                if let Some(callee) = node.child_by_field_name("function") {
                    let callee = unparenthesized(callee);
                    // An immediately invoked function is visited after its call.
                    let immediate = is_function(callee).then(|| callee.id());
                    let call = PendingCall {
                        scope,
                        position: node.start_byte(),
                        callee: self.callee(callee),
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
                        spread |= argument.kind() == "spread_element";
                        let passed = if spread {
                            Passed::Unknown
                        } else {
                            Passed::Position(position)
                        };
                        position += 1;
                        let sources = self.sources(argument, scope);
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

    fn enter_function(&mut self, node: Node<'_>, depth: usize, id: usize) {
        let outer = self.current();
        self.function_nodes.insert(node.id(), id);
        let this = self.bind_function(node, outer, id);
        let inner = self.push_scope(depth, Some((id, this)));

        if matches!(node.kind(), "function_expression" | "generator_function")
            && let Some(name) = node.child_by_field_name("name")
        {
            self.declare(inner, self.text(name), Binding::Function(id));
        }
        if let Some(body) = node.child_by_field_name("body")
            && body.kind() != "statement_block"
        {
            self.add_return(id, body, inner);
        }
        if let Some(single) = node.child_by_field_name("parameter") {
            self.declare_pattern(inner, single, Binding::Parameter(id));
        }
        if let Some(list) = node.child_by_field_name("parameters") {
            let mut cursor = list.walk();
            for parameter in list.named_children(&mut cursor) {
                self.declare_pattern(inner, parameter, Binding::Parameter(id));
            }
        }
    }

    /// Records the names under which a function can be called from `outer`.
    /// Returns what `this` means inside it.
    fn bind_function(&mut self, node: Node<'_>, outer: usize, id: usize) -> This {
        let inherited = if node.kind() == "arrow_function" {
            self.scopes[outer].this
        } else {
            None
        };
        match node.kind() {
            "function_declaration" | "generator_function_declaration" => {
                if let Some(name) = node.child_by_field_name("name") {
                    self.declare(outer, self.text(name), Binding::Function(id));
                }
                return None;
            }
            "method_definition" => {
                let parent = node.parent()?;
                let container = match parent.kind() {
                    "class_body" => parent.parent().unwrap_or(parent),
                    _ => parent,
                };
                let is_static = has_token(node, "static");
                if let Some(name) = node.child_by_field_name("name") {
                    // Accessors are read as properties: calling the name calls
                    // what they give, and hides any method of a base class.
                    if has_token(node, "get") || has_token(node, "set") {
                        self.shadow(container.id(), self.text(name), is_static);
                    } else {
                        self.add_member(container.id(), self.text(name), is_static, id);
                    }
                }
                return Some((container.id(), is_static));
            }
            _ => {}
        }
        let Some((parent, value)) = functions::owner(node) else {
            return inherited;
        };
        let is_value = |field| parent.child_by_field_name(field) == Some(value);
        match parent.kind() {
            "variable_declarator" if is_value("value") => {
                if let Some(name) = parent.child_by_field_name("name")
                    && name.kind() == "identifier"
                {
                    let scope = self.declaration_scope(parent, outer);
                    self.declare(scope, self.text(name), Binding::Function(id));
                }
            }
            "assignment_expression" if is_value("right") => {
                if let Some(left) = parent.child_by_field_name("left")
                    && left.kind() == "identifier"
                {
                    self.written_nodes.insert(left.id());
                    self.assign(outer, self.text(left), Some(id), left);
                }
            }
            "pair" if is_value("value") => {
                if let Some(object) = parent.parent()
                    && let Some(key) = parent.child_by_field_name("key")
                {
                    self.add_member(object.id(), self.text(key), false, id);
                    if node.kind() != "arrow_function" {
                        return Some((object.id(), false));
                    }
                }
            }
            "field_definition" if is_value("value") => {
                if let Some(class) = parent.parent().and_then(|body| body.parent())
                    && let Some(property) = parent.child_by_field_name("property")
                {
                    let is_static = has_token(parent, "static");
                    self.add_member(class.id(), self.text(property), is_static, id);
                    return Some((class.id(), is_static));
                }
            }
            _ => {}
        }
        inherited
    }

    fn record_base(&mut self, class: Node<'_>, scope: usize) {
        let mut cursor = class.walk();
        let base = class
            .named_children(&mut cursor)
            .find(|child| child.kind() == "class_heritage")
            .and_then(|heritage| heritage.named_child(0))
            .filter(|base| base.kind() == "identifier");
        if let Some(base) = base {
            let named = (scope, class.start_byte(), self.text(base));
            self.bases.insert(class.id(), named);
        }
    }

    fn declaration_scope(&self, declarator: Node<'_>, current: usize) -> usize {
        match declarator.parent() {
            Some(parent) if parent.kind() == "variable_declaration" => {
                self.scopes[current].var_scope
            }
            _ => current,
        }
    }

    fn declarator(&mut self, node: Node<'_>, current: usize) {
        let Some(name) = node.child_by_field_name("name") else {
            return;
        };
        let scope = self.declaration_scope(node, current);
        if let Some(value) = node.child_by_field_name("value") {
            self.value_write(scope, current, name, value, true);
        }
        let binding = match node.child_by_field_name("value").map(unparenthesized) {
            None => Binding::Empty,
            // Bound when the function itself is visited.
            Some(value) if is_function(value) && name.kind() == "identifier" => return,
            Some(value) if value.kind() == "object" => Binding::Object(value.id()),
            Some(value) if value.kind() == "class" => Binding::Class(value.id()),
            Some(_) => Binding::Value,
        };
        self.declare_pattern(scope, name, binding);
    }

    fn callee(&self, node: Node<'_>) -> Callee {
        match node.kind() {
            "identifier" => Callee::Name(self.text(node)),
            "member_expression" => {
                let (Some(object), Some(property)) = (
                    node.child_by_field_name("object"),
                    node.child_by_field_name("property"),
                ) else {
                    return Callee::Dynamic;
                };
                match object.kind() {
                    "identifier" => Callee::Member {
                        object: self.text(object),
                        property: self.text(property),
                    },
                    "this" => Callee::ThisMember(self.text(property)),
                    "super" => Callee::SuperMember(self.text(property)),
                    _ if is_path(object) => Callee::Path(self.text(node)),
                    _ => Callee::Dynamic,
                }
            }
            _ => Callee::Dynamic,
        }
    }
}

/// Whether the expression is a chain of plain property accesses.
fn is_path(mut node: Node<'_>) -> bool {
    while node.kind() == "member_expression" {
        let Some(object) = node.child_by_field_name("object") else {
            return false;
        };
        node = object;
    }
    node.kind() == "identifier"
}

fn is_function(node: Node<'_>) -> bool {
    matches!(
        node.kind(),
        "function_expression" | "generator_function" | "arrow_function"
    )
}

fn has_token(node: Node<'_>, token: &str) -> bool {
    let mut cursor = node.walk();
    node.children(&mut cursor)
        .any(|child| !child.is_named() && child.kind() == token)
}
