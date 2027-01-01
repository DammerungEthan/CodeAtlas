//! C++ scopes, declarations and name resolution.
//!
//! Only what the file itself declares is known. Included headers are not read,
//! so inheritance, overloads and `virtual` declared elsewhere stay unseen.

use std::collections::{HashMap, HashSet};

use tree_sitter::Node;

use super::{Binding, Callee, Collector, PendingCall, Sink, SourceLocation, ValueWrite};
use crate::analyzer::cpp::{self, named};
use crate::models::{CallTarget, Confidence, FunctionInfo, FunctionKind};

#[derive(Default)]
pub(super) struct Symbols {
    /// Namespaces and classes around the current node, by syntax depth.
    frames: Vec<Frame>,
    /// Overloads by qualified name.
    functions: HashMap<String, Vec<Signature>>,
    classes: HashMap<String, Class>,
    namespaces: HashSet<String>,
    usings: Vec<String>,
    /// Declared type of a variable, and whether it is a pointer or reference.
    types: HashMap<(usize, String), (String, bool)>,
    /// `(function, qualified name, containing namespace or class)`.
    names: Vec<(usize, String, String)>,
}

struct Frame {
    depth: usize,
    prefix: String,
    class: Option<String>,
}

struct Class {
    scope: usize,
    has_base: bool,
}

struct Signature {
    types: Vec<String>,
    required: usize,
    most: usize,
    definitions: Vec<usize>,
    is_virtual: bool,
}

pub(super) struct CppCall {
    target: Target,
    arguments: usize,
    /// Qualified name of the namespace or class the call is written in.
    context: String,
    /// The class whose member the calling function is, if it is one.
    class: Option<String>,
}

enum Target {
    Name(String),
    Member {
        object: String,
        property: String,
        arrow: bool,
    },
    This(String),
    Qualified(Vec<String>),
}

fn join(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.to_owned()
    } else {
        format!("{prefix}::{name}")
    }
}

/// `a::b` gives `a::b`, `a` and the global namespace.
fn enclosing(context: &str) -> impl Iterator<Item = &str> {
    let mut next = Some(context);
    std::iter::from_fn(move || {
        let current = next?;
        next = (!current.is_empty()).then(|| current.rfind("::").map_or("", |i| &current[..i]));
        Some(current)
    })
}

impl Collector<'_> {
    pub(super) fn enter_cpp(&mut self, node: Node<'_>, depth: usize, function: Option<usize>) {
        let scope = self.current();
        if let Some(id) = function {
            self.cpp_function(node, depth, id);
            return;
        }
        match node.kind() {
            "namespace_definition" => {
                if let Some(name) = node.child_by_field_name("name") {
                    let mut prefix = self.cpp_prefix().to_owned();
                    for part in cpp::segments(name, self.source) {
                        prefix = join(&prefix, &part);
                        self.cpp.namespaces.insert(prefix.clone());
                    }
                    self.cpp.frames.push(Frame {
                        depth,
                        prefix,
                        class: None,
                    });
                }
            }
            "class_specifier" | "struct_specifier" | "union_specifier" => {
                if node.child_by_field_name("body").is_none() {
                    return;
                }
                let inner = self.push_scope(depth, None);
                if let Some(name) = node.child_by_field_name("name") {
                    let name = cpp::segments(name, self.source).join("::");
                    let prefix = join(self.cpp_prefix(), &name);
                    let has_base = named(node)
                        .iter()
                        .any(|child| child.kind() == "base_class_clause");
                    self.cpp.classes.insert(
                        prefix.clone(),
                        Class {
                            scope: inner,
                            has_base,
                        },
                    );
                    self.cpp.frames.push(Frame {
                        depth,
                        prefix: prefix.clone(),
                        class: Some(prefix),
                    });
                }
            }
            "compound_statement" | "for_statement" | "if_statement" | "while_statement"
            | "switch_statement" => {
                self.push_scope(depth, None);
            }
            "for_range_loop" => {
                let inner = self.push_scope(depth, None);
                if let Some(declarator) = node.child_by_field_name("declarator") {
                    self.cpp_declare(node, inner, declarator);
                }
            }
            "catch_clause" => {
                let inner = self.push_scope(depth, None);
                if let Some(list) = node.child_by_field_name("parameters") {
                    for parameter in named(list) {
                        if let Some(declarator) = parameter.child_by_field_name("declarator") {
                            self.cpp_declare(parameter, inner, declarator);
                        }
                    }
                }
            }
            "using_declaration" => {
                let mut cursor = node.walk();
                if node.children(&mut cursor).any(|c| c.kind() == "namespace")
                    && let Some(name) = named(node).first()
                {
                    let name = cpp::segments(*name, self.source).join("::");
                    self.cpp.usings.push(name);
                }
            }
            "declaration" | "field_declaration" => {
                let mut cursor = node.walk();
                let declarators: Vec<_> = node
                    .children_by_field_name("declarator", &mut cursor)
                    .collect();
                for declarator in declarators {
                    match cpp::function_declarator(declarator) {
                        // A prototype, outside any function body.
                        Some(prototype) if self.scopes[scope].function.is_none() => {
                            let name = cpp::declared_name(prototype, self.source).join("::");
                            if !name.is_empty() {
                                let key = join(self.cpp_prefix(), &name);
                                self.cpp_register(node, prototype, key, None);
                            }
                        }
                        // Also `Type name(argument);`, which reads the same.
                        _ => self.cpp_declare(node, scope, declarator),
                    }
                }
            }
            "qualified_identifier" => {
                if let Some(name) = node.child_by_field_name("name") {
                    self.written_nodes.insert(name.id());
                }
            }
            "identifier" if !self.written_nodes.contains(&node.id()) => {
                let line = node.start_position().row + 1;
                self.reads.push((scope, self.text(node), line));
            }
            "return_statement" | "co_return_statement" => {
                if let (Some(function), Some(value)) =
                    (self.scopes[scope].function, named(node).first())
                {
                    self.add_return(function, *value, scope);
                }
            }
            "assignment_expression" => self.cpp_assignment(node, scope),
            "update_expression" => {
                if let Some(argument) = node.child_by_field_name("argument")
                    && argument.kind() == "identifier"
                {
                    self.assignments.push((scope, self.text(argument), None));
                }
            }
            "call_expression" => self.cpp_call(node, scope),
            _ => {}
        }
    }

    pub(super) fn leave_cpp(&mut self, depth: usize) {
        if self.cpp.frames.last().is_some_and(|f| f.depth == depth) {
            self.cpp.frames.pop();
        }
    }

    fn cpp_prefix(&self) -> &str {
        self.cpp.frames.last().map_or("", |f| f.prefix.as_str())
    }

    fn cpp_register(
        &mut self,
        node: Node<'_>,
        declarator: Node<'_>,
        key: String,
        definition: Option<usize>,
    ) {
        let shape = cpp::shape(declarator, self.source);
        let mut cursor = node.walk();
        let mut is_virtual = node.children(&mut cursor).any(|c| c.kind() == "virtual");
        let mut cursor = declarator.walk();
        is_virtual |= declarator
            .children(&mut cursor)
            .any(|c| c.kind() == "virtual_specifier");
        let overloads = self.cpp.functions.entry(key).or_default();
        let index = overloads
            .iter()
            .position(|s| s.types == shape.types)
            .unwrap_or_else(|| {
                overloads.push(Signature {
                    types: shape.types,
                    required: shape.required,
                    most: shape.most,
                    definitions: Vec::new(),
                    is_virtual: false,
                });
                overloads.len() - 1
            });
        let signature = &mut overloads[index];
        // Defaults are usually written on the prototype only.
        signature.required = signature.required.min(shape.required);
        signature.is_virtual |= is_virtual;
        signature.definitions.extend(definition);
    }

    fn cpp_function(&mut self, node: Node<'_>, depth: usize, id: usize) {
        let outer = self.current();
        self.function_nodes.insert(node.id(), id);
        let mut out_of_line = None;
        let declarator = if node.kind() == "lambda_expression" {
            if let Some((parent, name)) = cpp::lambda_binding(node) {
                self.written_nodes.insert(name.id());
                let label = self.text(name);
                if parent.kind() == "init_declarator" {
                    self.declare(outer, label, Binding::Function(id));
                } else {
                    self.assignments.push((outer, label, Some(id)));
                }
            }
            node.child_by_field_name("declarator")
        } else {
            let Some(declarator) = cpp::definition_declarator(node) else {
                return;
            };
            let parts = cpp::declared_name(declarator, self.source);
            let friend = node
                .parent()
                .is_some_and(|p| p.kind() == "friend_declaration");
            // A friend belongs to the namespace around the class.
            let prefix = self
                .cpp
                .frames
                .iter()
                .rev()
                .find(|f| !friend || f.class.is_none())
                .map_or("", |f| f.prefix.as_str());
            let key = join(prefix, &parts.join("::"));
            let context = key.rfind("::").map_or("", |i| &key[..i]).to_owned();
            let in_class = !friend && self.cpp.frames.last().is_some_and(|f| f.class.is_some());
            let class = (in_class || parts.len() > 1).then(|| context.clone());
            if !in_class && parts.len() > 1 {
                out_of_line = self.cpp.classes.get(&context).map(|c| c.scope);
            }
            self.cpp.names.push((id, key.clone(), context.clone()));
            self.cpp_register(node, declarator, key, Some(id));
            self.cpp.frames.push(Frame {
                depth,
                prefix: context,
                class,
            });
            Some(declarator)
        };
        let inner = self.push_scope(depth, Some((id, None)));
        // A method defined outside its class still sees the fields.
        if let Some(class) = out_of_line {
            self.scopes[inner].parent = Some(class);
        }
        for parameter in declarator.map_or_else(Vec::new, cpp::parameter_nodes) {
            if let Some(declarator) = parameter.child_by_field_name("declarator")
                && let Some((name, _)) = cpp::declarator_name(declarator)
            {
                self.cpp_type(parameter, inner, declarator);
                self.written_nodes.insert(name.id());
                let label = self.text(name);
                self.declare(inner, label, Binding::Parameter(id));
            }
        }
    }

    /// Records the class a variable is declared with, when it is written down.
    fn cpp_type(&mut self, declaration: Node<'_>, scope: usize, declarator: Node<'_>) {
        let Some((name, mut indirect)) = cpp::declarator_name(declarator) else {
            return;
        };
        let Some(mut kind) = declaration.child_by_field_name("type") else {
            return;
        };
        if kind.kind() == "placeholder_type_specifier" {
            let Some(value) = declarator.child_by_field_name("value") else {
                return;
            };
            let field = match value.kind() {
                "new_expression" => {
                    indirect = true;
                    "type"
                }
                "compound_literal_expression" => "type",
                // `Type(...)`; kept only if it turns out to name a class.
                "call_expression" => "function",
                _ => return,
            };
            let Some(found) = value.child_by_field_name(field) else {
                return;
            };
            kind = found;
        }
        if matches!(
            kind.kind(),
            "class_specifier" | "struct_specifier" | "union_specifier"
        ) {
            let Some(named) = kind.child_by_field_name("name") else {
                return;
            };
            kind = named;
        }
        let kind = cpp::segments(kind, self.source).join("::");
        let name = self.text(name);
        self.cpp.types.insert((scope, name), (kind, indirect));
    }

    fn cpp_declare(&mut self, declaration: Node<'_>, scope: usize, declarator: Node<'_>) {
        let value = declarator.child_by_field_name("value");
        let target = declarator
            .child_by_field_name("declarator")
            .filter(|_| declarator.kind() == "init_declarator")
            .unwrap_or(declarator);
        // `auto [a, b] = f();`, possibly by reference.
        let mut inner = target;
        if inner.kind() == "reference_declarator"
            && let Some(bound) = named(inner).pop()
        {
            inner = bound;
        }
        if inner.kind() == "structured_binding_declarator" {
            for name in named(inner) {
                self.written_nodes.insert(name.id());
                let label = self.text(name);
                self.declare(scope, label.clone(), Binding::Value);
                if let Some(value) = value {
                    let mut sources = self.sources(value, scope);
                    sources.iter_mut().for_each(|source| source.uncertain());
                    self.values.push(ValueWrite {
                        scope,
                        name: label,
                        sources,
                        position: name.start_byte(),
                        initializer: true,
                    });
                }
            }
            return;
        }
        let Some((name, _)) = cpp::declarator_name(declarator) else {
            return;
        };
        self.written_nodes.insert(name.id());
        self.cpp_type(declaration, scope, declarator);
        // The lambda is bound when it is visited.
        if value.is_some_and(|v| v.kind() == "lambda_expression") && target.kind() == "identifier" {
            return;
        }
        let label = self.text(name);
        let binding = if value.is_some() {
            Binding::Value
        } else {
            Binding::Empty
        };
        self.declare(scope, label, binding);
        let Some(mut value) = value else {
            return;
        };
        // `auto x{f()};` keeps the result; `Type x{f()};` builds from it.
        let plain = declaration.child_by_field_name("type").is_some_and(|t| {
            matches!(
                t.kind(),
                "primitive_type" | "sized_type_specifier" | "placeholder_type_specifier"
            )
        });
        if plain
            && value.kind() == "initializer_list"
            && let [only] = named(value)[..]
        {
            value = only;
        }
        let sources = self.sources(value, scope);
        self.values.push(ValueWrite {
            scope,
            name: self.text(name),
            sources,
            position: name.start_byte(),
            initializer: true,
        });
    }

    fn cpp_assignment(&mut self, node: Node<'_>, scope: usize) {
        let (Some(left), Some(right)) = (
            node.child_by_field_name("left"),
            node.child_by_field_name("right"),
        ) else {
            return;
        };
        if left.kind() != "identifier" {
            return;
        }
        let plain = node
            .child_by_field_name("operator")
            .is_some_and(|op| op.kind() == "=");
        // A lambda records its own assignment with its id.
        if plain && right.kind() == "lambda_expression" {
            self.written_nodes.insert(left.id());
            return;
        }
        self.written_nodes.insert(left.id());
        self.assignments.push((scope, self.text(left), None));
        if plain {
            self.value_write(scope, scope, left, right, false);
        }
    }

    fn cpp_call(&mut self, node: Node<'_>, scope: usize) {
        let Some(callee) = node.child_by_field_name("function") else {
            return;
        };
        let callee = super::unparenthesized(callee);
        // Casts and `int(x)` are written like calls.
        let cast = matches!(callee.kind(), "primitive_type" | "sized_type_specifier")
            || (callee.kind() == "template_function"
                && callee.child_by_field_name("name").is_some_and(|name| {
                    matches!(
                        self.text(name).as_str(),
                        "static_cast" | "dynamic_cast" | "const_cast" | "reinterpret_cast"
                    )
                }));
        if cast {
            return;
        }
        let arguments = node
            .child_by_field_name("arguments")
            .map_or_else(Vec::new, named);
        let target = match callee.kind() {
            "identifier" => Some(Target::Name(self.text(callee))),
            "template_function" => callee
                .child_by_field_name("name")
                .map(|name| Target::Name(self.text(name))),
            "qualified_identifier" => Some(Target::Qualified(cpp::segments(callee, self.source))),
            "field_expression" => {
                let object = callee.child_by_field_name("argument");
                let field = callee.child_by_field_name("field");
                let arrow = callee
                    .child_by_field_name("operator")
                    .is_some_and(|op| op.kind() == "->");
                object.zip(field).and_then(|(object, field)| {
                    let property = cpp::segments(field, self.source).join("::");
                    match object.kind() {
                        "identifier" => Some(Target::Member {
                            object: self.text(object),
                            property,
                            arrow,
                        }),
                        "this" => Some(Target::This(property)),
                        _ => None,
                    }
                })
            }
            _ => None,
        };
        let callee_of = match target {
            Some(target) => Callee::Cpp(CppCall {
                target,
                arguments: arguments.len(),
                // `::f` names the global one.
                context: if self.text(callee).starts_with("::") {
                    String::new()
                } else {
                    self.cpp_prefix().to_owned()
                },
                class: self.cpp.frames.last().and_then(|f| f.class.clone()),
            }),
            None => Callee::Dynamic,
        };
        let immediate = (callee.kind() == "lambda_expression").then(|| callee.id());
        let call = PendingCall {
            scope,
            position: node.start_byte(),
            callee: callee_of,
            location: SourceLocation::of(node),
        };
        self.call_nodes.insert(node.id(), self.calls.len());
        self.calls.push((call, immediate));
        for argument in arguments {
            let sources = self.sources(argument, scope);
            if !sources.is_empty() {
                self.sinks.push(Sink {
                    sources,
                    consumer: Some(node.id()),
                });
            }
        }
    }

    /// The qualified name that `name` refers to from `context`, if the file
    /// declares it.
    fn cpp_find(&self, context: &str, name: &str) -> Option<String> {
        enclosing(context)
            .chain(self.cpp.usings.iter().map(String::as_str))
            .map(|prefix| join(prefix, name))
            .find(|key| self.cpp.functions.contains_key(key) || self.cpp.classes.contains_key(key))
    }

    /// Chooses an overload by the number of arguments.
    fn cpp_pick(
        &self,
        key: &str,
        arguments: usize,
        label: String,
        uncertain: impl Fn(bool) -> bool,
    ) -> (CallTarget, Confidence) {
        let unknown = (
            CallTarget::Unknown(Some(label.clone())),
            Confidence::Unresolved,
        );
        let Some(overloads) = self.cpp.functions.get(key) else {
            return unknown;
        };
        let mut fitting = overloads
            .iter()
            .filter(|s| s.required <= arguments && arguments <= s.most);
        let (Some(signature), None) = (fitting.next(), fitting.next()) else {
            return unknown;
        };
        match signature.definitions[..] {
            [] => (CallTarget::External(label), Confidence::Unresolved),
            [id] if overloads.len() == 1 && !uncertain(signature.is_virtual) => {
                (CallTarget::Local(id), Confidence::Resolved)
            }
            [id] => (CallTarget::Local(id), Confidence::Partial),
            _ => unknown,
        }
    }

    /// Whether a member of `class` could be replaced by a derived class.
    fn cpp_overridable(&self, class: &str, is_virtual: bool) -> bool {
        is_virtual || self.cpp.classes.get(class).is_none_or(|c| c.has_base)
    }

    pub(super) fn resolve_cpp(
        &self,
        scope: usize,
        call: &CppCall,
        writes: &HashMap<(Option<usize>, &str), Vec<Option<usize>>>,
    ) -> (CallTarget, Confidence) {
        let unknown = |name: String| (CallTarget::Unknown(Some(name)), Confidence::Unresolved);
        let external = |name: String| (CallTarget::External(name), Confidence::Unresolved);
        let arguments = call.arguments;
        match &call.target {
            Target::Name(name) => {
                // Variables and lambdas hide functions.
                if let Some((declared, binding)) = self.lookup(scope, name) {
                    let written = writes
                        .get(&(Some(declared), name.as_str()))
                        .map_or(&[][..], Vec::as_slice);
                    return match (binding, written) {
                        (Binding::Function(id), []) => {
                            (CallTarget::Local(id), Confidence::Resolved)
                        }
                        (Binding::Function(id), _) => (CallTarget::Local(id), Confidence::Partial),
                        (Binding::Empty, &[Some(id)]) => {
                            (CallTarget::Local(id), Confidence::Partial)
                        }
                        _ => unknown(name.clone()),
                    };
                }
                let Some(mut key) = self.cpp_find(&call.context, name) else {
                    return external(name.clone());
                };
                // A class name builds an object.
                if !self.cpp.functions.contains_key(&key) {
                    key = join(&key, name);
                }
                let owner = key.rfind("::").map_or("", |i| &key[..i]);
                let member = self.cpp.classes.contains_key(owner);
                self.cpp_pick(&key, arguments, name.clone(), |is_virtual| {
                    match &call.class {
                        _ if member => {
                            call.class.as_deref() == Some(owner)
                                && self.cpp_overridable(owner, is_virtual)
                        }
                        // A base class or a header may declare a closer one.
                        Some(class) if !self.cpp.namespaces.contains(class) => {
                            self.cpp_overridable(class, false)
                        }
                        _ => false,
                    }
                })
            }
            Target::This(property) => {
                let label = format!("this->{property}");
                match &call.class {
                    Some(class) => {
                        self.cpp_pick(&join(class, property), arguments, label, |is_virtual| {
                            self.cpp_overridable(class, is_virtual)
                        })
                    }
                    None => unknown(label),
                }
            }
            Target::Member {
                object,
                property,
                arrow,
            } => {
                let label = format!("{object}{}{property}", if *arrow { "->" } else { "." });
                let Some((declared, binding)) = self.lookup(scope, object) else {
                    return external(label);
                };
                let kind = self.cpp.types.get(&(declared, object.clone()));
                let (Some((kind, indirect)), false) = (kind, matches!(binding, Binding::Ambiguous))
                else {
                    return unknown(label);
                };
                let Some(class) = self
                    .cpp_find(&call.context, kind)
                    .filter(|key| self.cpp.classes.contains_key(key))
                else {
                    // A type from elsewhere, such as the standard library.
                    return external(label);
                };
                self.cpp_pick(&join(&class, property), arguments, label, |is_virtual| {
                    *indirect && self.cpp_overridable(&class, is_virtual)
                })
            }
            Target::Qualified(parts) => {
                let path = parts.join("::");
                match self.cpp_find(&call.context, &path) {
                    Some(mut key) => {
                        if !self.cpp.functions.contains_key(&key)
                            && let Some(last) = parts.last()
                        {
                            key = join(&key, last);
                        }
                        self.cpp_pick(&key, arguments, path, |_| false)
                    }
                    None => external(path),
                }
            }
        }
    }

    /// Gives functions their qualified names and tells methods apart.
    pub(super) fn name_cpp(&self, functions: &mut [FunctionInfo]) {
        for (id, name, context) in &self.cpp.names {
            let info = &mut functions[*id];
            info.name.clone_from(name);
            if !context.is_empty() && !self.cpp.namespaces.contains(context) {
                info.kind = FunctionKind::ClassMethod;
            }
        }
    }
}
