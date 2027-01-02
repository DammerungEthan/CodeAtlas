//! C++ scopes, declarations and name resolution.
//!
//! Only what the file itself declares is known. Included headers are not read,
//! so inheritance, overloads and `virtual` declared elsewhere stay unseen.

use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
};

use tree_sitter::Node;

use super::{Binding, Callee, Collector, PendingCall, Sink, SourceLocation, ValueWrite};
use crate::analyzer::data_flow::Consumer;
use crate::analyzer::{
    cpp::{self, named},
    frontend::{Frontend, Writes},
};
use crate::models::{CallTarget, FunctionInfo, FunctionKind, Passed, Reason, Why};

#[derive(Default)]
pub(super) struct Symbols {
    /// Macro nodes of the file and the ids of their functions.
    macro_ids: HashMap<usize, usize>,
    /// Reading an included header: only its declarations are kept.
    pub(super) header: bool,
    /// Namespaces and classes around the current node, by syntax depth.
    frames: Vec<Frame>,
    /// Overloads by qualified name.
    functions: HashMap<String, Vec<Signature>>,
    classes: HashMap<String, Class>,
    namespaces: HashSet<String>,
    usings: Vec<String>,
    /// Declared type of a variable.
    types: HashMap<(usize, String), VarType>,
    /// Function-like macros of the file; `None` marks a redefinition.
    macros: HashMap<String, Option<usize>>,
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
    /// Base classes as written.
    bases: Vec<String>,
}

/// What is written about the type of a variable or result.
#[derive(Clone)]
struct VarType {
    name: String,
    /// Namespace or class where the name was written.
    context: String,
    /// A pointer or reference, so the object may be of a derived class.
    indirect: bool,
    /// A smart pointer or `optional`, whose object is reached with `->`.
    wrapper: bool,
    /// Written as a pointer, which matters to choose an overload.
    pointer: bool,
    /// What a container or array holds.
    element: Option<Box<VarType>>,
}

/// A type as far as overloads are told apart: its name and whether it is a
/// pointer. Constness and references are left out.
type Kind = (String, bool);

/// What is written about one argument of a call.
enum Argument {
    Known(Kind),
    Variable(String),
    /// `&name`.
    Address(String),
    Other,
}

struct Signature {
    types: Vec<String>,
    required: usize,
    most: usize,
    definitions: Vec<usize>,
    is_virtual: bool,
    returns: Option<VarType>,
    /// Parameter types, where written.
    kinds: Vec<Option<Kind>>,
}

pub(super) struct CppCall {
    target: Target,
    arguments: Vec<Argument>,
    /// Qualified name of the namespace or class the call is written in.
    context: String,
    /// The class whose member the calling function is, if it is one.
    class: Option<String>,
}

enum Target {
    Name(String),
    /// `a.b()->c()`: what the chain starts at, its links and the method.
    Member {
        root: Root,
        /// Each link and whether it is reached through `->`.
        steps: Vec<(Step, bool)>,
        method: String,
        arrow: bool,
        label: String,
    },
    Qualified(Vec<String>),
    /// An object being built, by the name of its class.
    Construct(String),
}

enum Root {
    Variable(String),
    This,
    Call(String, usize),
}

enum Step {
    /// `[i]`.
    Element,
    Field(String),
    Call(String, usize),
}

/// Where a class or its bases declare a member.
enum Owner {
    In(String),
    /// Not declared; `unseen` when a base that could declare it is not known.
    Missing {
        unseen: bool,
    },
}

/// Standard types that stand for the object they hold.
const WRAPPERS: [&str; 4] = ["unique_ptr", "shared_ptr", "weak_ptr", "optional"];
const MAKERS: [&str; 2] = ["make_unique", "make_shared"];
/// Standard containers, by the template argument their elements have.
const SEQUENCES: [&str; 6] = ["vector", "array", "deque", "list", "span", "forward_list"];
const MAPS: [&str; 2] = ["map", "unordered_map"];
/// Container methods that give one element.
const ACCESSORS: [&str; 3] = ["at", "front", "back"];

/// The first template argument of `name<T>`, however it is qualified, when
/// `name` is one of `accepted`.
fn template_argument<'a>(node: Node<'a>, source: &str, accepted: &[&str]) -> Option<Node<'a>> {
    nth_template_argument(node, source, accepted, 0)
}

fn nth_template_argument<'a>(
    mut node: Node<'a>,
    source: &str,
    accepted: &[&str],
    index: usize,
) -> Option<Node<'a>> {
    while node.kind() == "qualified_identifier" {
        node = node.child_by_field_name("name")?;
    }
    if !matches!(node.kind(), "template_type" | "template_function") {
        return None;
    }
    let name = node.child_by_field_name("name")?;
    if !accepted.contains(&source.get(name.byte_range())?) {
        return None;
    }
    let argument = named(node.child_by_field_name("arguments")?)
        .into_iter()
        .nth(index)?;
    argument.child_by_field_name("type")
}

/// Whether a declarator writes a `*`.
fn is_pointer(mut node: Node<'_>) -> bool {
    loop {
        if node.kind() == "pointer_declarator" {
            return true;
        }
        let Some(inner) = node
            .child_by_field_name("declarator")
            .or_else(|| (node.kind() == "reference_declarator").then(|| named(node).pop())?)
        else {
            return false;
        };
        node = inner;
    }
}

fn is_array(node: Node<'_>) -> bool {
    let inner = match node.kind() {
        "init_declarator" => node.child_by_field_name("declarator"),
        _ => Some(node),
    };
    inner.is_some_and(|n| n.kind() == "array_declarator")
}

fn last_part(name: &str) -> &str {
    name.rsplit("::").next().unwrap_or(name)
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

pub(crate) struct Cpp;

impl Frontend for Cpp {
    fn grammar(&self) -> tree_sitter::Language {
        tree_sitter_cpp::LANGUAGE.into()
    }

    /// Removes annotation macros, which hide declarations from the parser.
    fn prepare<'a>(&self, source: &'a str, headers: &[String]) -> (Cow<'a, str>, Vec<String>) {
        let names: HashSet<&str> = headers
            .iter()
            .map(String::as_str)
            .chain([source])
            .flat_map(cpp::annotations)
            .collect();
        if names.is_empty() {
            return (Cow::Borrowed(source), headers.to_vec());
        }
        (
            Cow::Owned(cpp::blank(source, &names)),
            headers.iter().map(|h| cpp::blank(h, &names)).collect(),
        )
    }

    fn extract(&self, node: Node<'_>, source: &str, id: usize) -> Option<FunctionInfo> {
        cpp::extract(node, source, id)
    }

    fn enter(
        &self,
        collector: &mut Collector<'_>,
        node: Node<'_>,
        depth: usize,
        function: Option<usize>,
    ) {
        // A macro is a function of the graph but opens no C++ scope.
        if let Some(id) = function
            && node.kind() == "preproc_function_def"
        {
            collector.cpp.macro_ids.insert(node.id(), id);
            collector.enter_cpp(node, depth, None);
            return;
        }
        collector.enter_cpp(node, depth, function);
    }

    fn leave(&self, collector: &mut Collector<'_>, depth: usize) {
        collector.leave_cpp(depth);
    }

    fn branches<'t>(&self, node: Node<'t>) -> Option<Vec<Node<'t>>> {
        (node.kind() == "conditional_expression").then(|| {
            ["consequence", "alternative"]
                .into_iter()
                .filter_map(|field| node.child_by_field_name(field))
                .collect()
        })
    }

    /// They give a `bool`.
    fn logical_operators_keep_values(&self) -> bool {
        false
    }

    fn describe(&self, collector: &Collector<'_>, functions: &mut [FunctionInfo]) {
        collector.name_cpp(functions);
    }
}

impl Collector<'_> {
    pub(super) fn enter_cpp(&mut self, node: Node<'_>, depth: usize, function: Option<usize>) {
        let scope = self.current();
        if let Some(id) = function {
            self.cpp_function(node, depth, id);
            return;
        }
        match node.kind() {
            "new_expression" => {
                if let Some(kind) = node.child_by_field_name("type") {
                    let arguments = node
                        .child_by_field_name("arguments")
                        .map_or_else(Vec::new, named);
                    let kind = cpp::segments(kind, self.source).join("::");
                    self.cpp_construct(node, scope, &kind, arguments);
                }
            }
            "compound_literal_expression" => {
                if let Some(kind) = node.child_by_field_name("type") {
                    let arguments = node
                        .child_by_field_name("value")
                        .map_or_else(Vec::new, named);
                    let kind = cpp::segments(kind, self.source).join("::");
                    self.cpp_construct(node, scope, &kind, arguments);
                }
            }
            "field_initializer" => self.cpp_initializer(node, scope),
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
                    let bases = named(node)
                        .into_iter()
                        .filter(|child| child.kind() == "base_class_clause")
                        .flat_map(named)
                        .filter(|child| child.kind() != "access_specifier")
                        .map(|base| cpp::segments(base, self.source).join("::"))
                        .collect();
                    self.cpp.classes.insert(
                        prefix.clone(),
                        Class {
                            scope: inner,
                            bases,
                        },
                    );
                    self.cpp.frames.push(Frame {
                        depth,
                        prefix: prefix.clone(),
                        class: Some(prefix),
                    });
                }
                // Constructors are usually written above the fields they fill.
                for field in node
                    .child_by_field_name("body")
                    .map_or_else(Vec::new, named)
                {
                    if field.kind() == "field_declaration" {
                        let mut cursor = field.walk();
                        for declarator in field.children_by_field_name("declarator", &mut cursor) {
                            if cpp::function_declarator(declarator).is_none() {
                                self.cpp_type(field, inner, declarator);
                            }
                        }
                    }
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
                    self.cpp_loop_variable(node, inner, declarator);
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
                        // `Type name(argument);` building an object.
                        Some(built)
                            if self.scopes[scope].function.is_some()
                                && self.cpp_built(node, built, scope) => {}
                        // A prototype, outside any function body.
                        Some(prototype) if self.scopes[scope].function.is_none() => {
                            let name = cpp::declared_name(prototype, self.source).join("::");
                            if !name.is_empty() {
                                let key = join(self.cpp_prefix(), &name);
                                self.cpp_register(node, prototype, key, None);
                            }
                        }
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
                    self.assign(scope, self.text(argument), None, argument);
                }
            }
            "call_expression" => self.cpp_call(node, scope),
            "preproc_function_def" => self.cpp_macro(node, depth),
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
        let returns = node.child_by_field_name("type").and_then(|kind| {
            let indirect = node
                .child_by_field_name("declarator")
                .is_some_and(|d| matches!(d.kind(), "pointer_declarator" | "reference_declarator"));
            self.var_type(kind, indirect)
        });
        let shape = cpp::shape(declarator, self.source);
        let kinds = cpp::parameter_nodes(declarator)
            .into_iter()
            .map(|parameter| {
                let written = parameter.child_by_field_name("type")?;
                let pointer = parameter
                    .child_by_field_name("declarator")
                    .is_some_and(|d| is_pointer(d) || d.kind().contains("pointer"));
                Some((cpp::segments(written, self.source).join("::"), pointer))
            })
            .collect();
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
                    returns: None,
                    kinds,
                });
                overloads.len() - 1
            });
        let signature = &mut overloads[index];
        // Defaults are usually written on the prototype only.
        signature.required = signature.required.min(shape.required);
        signature.is_virtual |= is_virtual;
        signature.returns = returns.or(signature.returns.take());
        signature.definitions.extend(definition);
    }

    fn cpp_function(&mut self, node: Node<'_>, depth: usize, id: usize) {
        let outer = self.current();
        if self.cpp.header {
            // Declared for the file being shown, but defined elsewhere.
            if node.kind() == "function_definition"
                && let Some(declarator) = cpp::definition_declarator(node)
            {
                let name = cpp::declared_name(declarator, self.source).join("::");
                let key = join(self.cpp_prefix(), &name);
                self.cpp_register(node, declarator, key, None);
            }
            return;
        }
        self.function_nodes.insert(node.id(), id);
        let mut out_of_line = None;
        let declarator = if node.kind() == "lambda_expression" {
            if let Some((parent, name)) = cpp::lambda_binding(node) {
                self.written_nodes.insert(name.id());
                let label = self.text(name);
                if parent.kind() == "init_declarator" {
                    self.declare(outer, label, Binding::Function(id));
                } else {
                    self.assign(outer, label, Some(id), name);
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

    /// The type named by a type node.
    fn var_type(&self, mut kind: Node<'_>, mut indirect: bool) -> Option<VarType> {
        if matches!(
            kind.kind(),
            "class_specifier" | "struct_specifier" | "union_specifier"
        ) {
            kind = kind.child_by_field_name("name")?;
        }
        // `std::vector<Type> v`: remember what `v[i]` is.
        let element = template_argument(kind, self.source, &SEQUENCES)
            .or_else(|| nth_template_argument(kind, self.source, &MAPS, 1))
            .and_then(|held| self.var_type(held, false))
            .map(Box::new);
        let held = template_argument(kind, self.source, &WRAPPERS);
        let wrapper = held.is_some();
        if let Some(held) = held {
            kind = held;
            indirect = true;
        }
        Some(VarType {
            name: cpp::segments(kind, self.source).join("::"),
            context: self.cpp_prefix().to_owned(),
            indirect,
            wrapper,
            pointer: false,
            element,
        })
    }

    /// Records the class a variable is declared with, when it is written down.
    fn cpp_type(&mut self, declaration: Node<'_>, scope: usize, declarator: Node<'_>) {
        let Some((name, mut indirect)) = cpp::declarator_name(declarator) else {
            return;
        };
        let Some(mut kind) = declaration.child_by_field_name("type") else {
            return;
        };
        let mut wrapper = false;
        if kind.kind() == "placeholder_type_specifier" {
            let Some(value) = declarator.child_by_field_name("value") else {
                return;
            };
            let found = match value.kind() {
                "new_expression" => {
                    indirect = true;
                    value.child_by_field_name("type")
                }
                "compound_literal_expression" => value.child_by_field_name("type"),
                // `Type(...)`, a function's result or `make_unique<Type>()`.
                "call_expression" => value.child_by_field_name("function").map(|callee| {
                    match template_argument(callee, self.source, &MAKERS) {
                        Some(made) => {
                            wrapper = true;
                            indirect = true;
                            made
                        }
                        None => callee,
                    }
                }),
                _ => None,
            };
            let Some(found) = found else {
                return;
            };
            kind = found;
        }
        let Some(mut found) = self.var_type(kind, indirect) else {
            return;
        };
        found.wrapper |= wrapper;
        found.pointer = !found.wrapper
            && (is_pointer(declarator)
                || declarator
                    .child_by_field_name("value")
                    .is_some_and(|v| v.kind() == "new_expression"));
        if is_array(declarator) {
            found.element = Some(Box::new(found.clone()));
        }
        let name = self.text(name);
        self.cpp.types.insert((scope, name), found);
    }

    /// `for (auto& x : items)` gives `x` the type of an element.
    fn cpp_loop_variable(&mut self, node: Node<'_>, scope: usize, declarator: Node<'_>) {
        let auto = node
            .child_by_field_name("type")
            .is_some_and(|t| t.kind() == "placeholder_type_specifier");
        let (Some(range), Some((name, _))) = (
            node.child_by_field_name("right"),
            cpp::declarator_name(declarator),
        ) else {
            return;
        };
        if !auto || range.kind() != "identifier" {
            return;
        }
        let class = self.cpp.frames.last().and_then(|f| f.class.clone());
        let range = self.text(range);
        if let Ok(found) = self.cpp_variable(scope, class.as_deref(), &range)
            && let Some(element) = found.element
        {
            let name = self.text(name);
            self.cpp.types.insert((scope, name), *element);
        }
    }

    /// The class `written` names from `context`, if the file declares it.
    fn cpp_class(&self, context: &str, written: &str) -> Option<String> {
        enclosing(context)
            .chain(self.cpp.usings.iter().map(String::as_str))
            .map(|prefix| join(prefix, written))
            .find(|key| self.cpp.classes.contains_key(key))
    }

    fn cpp_constructed(&self, class: &str) -> bool {
        self.cpp
            .functions
            .contains_key(&join(class, last_part(class)))
    }

    fn push_cpp_call(
        &mut self,
        node: Node<'_>,
        scope: usize,
        target: Option<(Target, Vec<Argument>)>,
        context: String,
        immediate: Option<usize>,
    ) {
        let callee = match target {
            Some((target, arguments)) => Callee::Cpp(CppCall {
                target,
                arguments,
                context,
                class: self.cpp.frames.last().and_then(|f| f.class.clone()),
            }),
            None => Callee::Dynamic,
        };
        let call = PendingCall {
            scope,
            position: node.start_byte(),
            callee,
            location: SourceLocation::of(node),
        };
        self.calls.push((call, immediate));
    }

    fn cpp_hint(&self, mut node: Node<'_>) -> Argument {
        node = super::unparenthesized(node);
        let known = |name: &str| Argument::Known((name.to_owned(), false));
        match node.kind() {
            "identifier" => Argument::Variable(self.text(node)),
            "pointer_expression" => {
                let address = node
                    .child_by_field_name("operator")
                    .is_some_and(|op| op.kind() == "&");
                match node.child_by_field_name("argument") {
                    Some(name) if address && name.kind() == "identifier" => {
                        Argument::Address(self.text(name))
                    }
                    _ => Argument::Other,
                }
            }
            "true" | "false" => known("bool"),
            "char_literal" => known("char"),
            "string_literal" | "raw_string_literal" => Argument::Known(("char".to_owned(), true)),
            "number_literal" => {
                let text = self.text(node).to_ascii_lowercase();
                let hex = text.starts_with("0x");
                // Suffixed and hexadecimal numbers have types that depend on
                // their size.
                if hex || text.ends_with(['u', 'l', 'z']) {
                    Argument::Other
                } else if text.ends_with('f') {
                    known("float")
                } else if text.contains(['.', 'e']) {
                    known("double")
                } else {
                    known("int")
                }
            }
            "compound_literal_expression" | "new_expression" => node
                .child_by_field_name("type")
                .map_or(Argument::Other, |kind| {
                    Argument::Known((
                        cpp::segments(kind, self.source).join("::"),
                        node.kind() == "new_expression",
                    ))
                }),
            _ => Argument::Other,
        }
    }

    fn cpp_hints(&self, arguments: &[Node<'_>]) -> Vec<Argument> {
        arguments.iter().map(|&a| self.cpp_hint(a)).collect()
    }

    fn cpp_arguments(&mut self, node: Node<'_>, scope: usize, arguments: &[Node<'_>]) {
        let mut spread = false;
        let arguments = arguments.iter().filter(|a| a.kind() != "comment");
        for (position, &argument) in arguments.enumerate() {
            spread |= argument.kind() == "parameter_pack_expansion";
            let passed = if spread {
                Passed::Unknown
            } else {
                Passed::Position(position)
            };
            let sources = self.sources(argument, scope);
            if !sources.is_empty() {
                self.sinks.push(Sink {
                    sources,
                    consumer: Consumer::Call(node.id(), passed),
                });
            }
        }
    }

    /// A call to the constructor of `written`, when the file declares one.
    fn cpp_construct(
        &mut self,
        node: Node<'_>,
        scope: usize,
        written: &str,
        arguments: Vec<Node<'_>>,
    ) {
        if self.cpp.header {
            return;
        }
        let context = self.cpp_prefix().to_owned();
        let Some(class) = self.cpp_class(&context, written) else {
            return;
        };
        if !self.cpp_constructed(&class) {
            return;
        }
        let target = Some((Target::Construct(class), self.cpp_hints(&arguments)));
        self.call_nodes.insert(node.id(), self.calls.len());
        self.push_cpp_call(node, scope, target, context, None);
        self.cpp_arguments(node, scope, &arguments);
    }

    /// `Type name(a, b);` parses as a prototype when the arguments are plain
    /// names. Reports whether it was taken as building an object.
    fn cpp_built(&mut self, declaration: Node<'_>, declarator: Node<'_>, scope: usize) -> bool {
        let (Some(kind), Some(name)) = (
            declaration.child_by_field_name("type"),
            declarator.child_by_field_name("declarator"),
        ) else {
            return false;
        };
        if name.kind() != "identifier" {
            return false;
        }
        let context = self.cpp_prefix().to_owned();
        let written = cpp::segments(kind, self.source).join("::");
        if self
            .cpp_class(&context, &written)
            .is_none_or(|class| !self.cpp_constructed(&class))
        {
            return false;
        }
        let parameters = cpp::parameter_nodes(declarator);
        let mut values = Vec::with_capacity(parameters.len());
        for parameter in &parameters {
            let argument = parameter.child_by_field_name("type");
            match argument {
                Some(argument)
                    if argument.kind() == "type_identifier"
                        && parameter.child_by_field_name("declarator").is_none()
                        && self.cpp_class(&context, &self.text(argument)).is_none() =>
                {
                    values.push(argument);
                }
                _ => return false,
            }
        }
        for &value in &values {
            let line = value.start_position().row + 1;
            self.reads.push((scope, self.text(value), line));
        }
        self.written_nodes.insert(name.id());
        self.cpp_type(declaration, scope, name);
        let label = self.text(name);
        self.declare(scope, label, Binding::Value);
        let hints = values
            .iter()
            .map(|&value| Argument::Variable(self.text(value)))
            .collect();
        if let Some(class) = self.cpp_class(&context, &written) {
            self.push_cpp_call(
                declarator,
                scope,
                Some((Target::Construct(class), hints)),
                context,
                None,
            );
        }
        true
    }

    /// `: Base(x), member_(y)` in a constructor.
    fn cpp_initializer(&mut self, node: Node<'_>, scope: usize) {
        let parts = named(node);
        let (Some(&name), Some(&list)) = (parts.first(), parts.last()) else {
            return;
        };
        let Some(class) = self.cpp.frames.last().and_then(|f| f.class.clone()) else {
            return;
        };
        let name = cpp::segments(name, self.source).join("::");
        let field = self
            .cpp
            .classes
            .get(&class)
            .and_then(|c| self.cpp.types.get(&(c.scope, name.clone())));
        let written = match field {
            Some(field) if field.indirect => return,
            Some(field) => field.name.clone(),
            // A base class, or this class delegating to itself.
            None => name,
        };
        self.cpp_construct(node, scope, &written, named(list));
    }

    /// A function-like macro and the calls its replacement makes.
    fn cpp_macro(&mut self, node: Node<'_>, depth: usize) {
        if self.cpp.header {
            return;
        }
        let Some(name) = node.child_by_field_name("name") else {
            return;
        };
        let name = self.text(name);
        let id = self.cpp.macro_ids.get(&node.id()).copied();
        let Some(id) = id else {
            return;
        };
        self.cpp
            .macros
            .entry(name)
            .and_modify(|existing| *existing = None)
            .or_insert(Some(id));
        let parameters: Vec<String> = node
            .child_by_field_name("parameters")
            .map_or_else(Vec::new, named)
            .into_iter()
            .map(|p| self.text(p))
            .collect();
        let Some(body) = node.child_by_field_name("value") else {
            return;
        };
        let scope = self.push_scope(depth, Some((id, None)));
        for (callee, arguments) in cpp::replacement_calls(self.text(body).as_str()) {
            if parameters.contains(&callee) {
                continue;
            }
            let hints = (0..arguments).map(|_| Argument::Other).collect();
            let target = Some((Target::Name(callee), hints));
            self.push_cpp_call(node, scope, target, String::new(), None);
        }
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
        // A header's globals would clash with their definitions.
        if self.cpp.header && declaration.kind() != "field_declaration" {
            return;
        }
        self.cpp_default_construction(declaration, scope, declarator);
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
        if self.cpp.header {
            return;
        }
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

    /// `Type x;`, `Type x(1);` and `Type x{1};` call a constructor.
    fn cpp_default_construction(
        &mut self,
        declaration: Node<'_>,
        scope: usize,
        declarator: Node<'_>,
    ) {
        if declaration.kind() != "declaration" {
            return;
        }
        let mut cursor = declaration.walk();
        if declaration
            .children(&mut cursor)
            .any(|c| c.kind() == "storage_class_specifier" && self.text(c) == "extern")
        {
            return;
        }
        let (name, value) = match declarator.kind() {
            "identifier" => (declarator, None),
            "init_declarator" => (
                match declarator.child_by_field_name("declarator") {
                    Some(name) => name,
                    None => return,
                },
                declarator.child_by_field_name("value"),
            ),
            _ => return,
        };
        let arguments = match value {
            None => Vec::new(),
            Some(list) if matches!(list.kind(), "argument_list" | "initializer_list") => {
                named(list)
            }
            // A copy or a result; any construction is written in the value.
            Some(_) => return,
        };
        if name.kind() != "identifier" {
            return;
        }
        let Some(kind) = declaration.child_by_field_name("type") else {
            return;
        };
        let written = cpp::segments(kind, self.source).join("::");
        self.cpp_construct(declarator, scope, &written, arguments);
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
        self.assign(scope, self.text(left), None, left);
        if plain {
            self.value_write(scope, scope, left, right, false);
        }
    }

    fn cpp_call(&mut self, node: Node<'_>, scope: usize) {
        if self.cpp.header {
            return;
        }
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
        // `make_unique<Type>(...)` also builds the object.
        if let Some(made) = template_argument(callee, self.source, &MAKERS)
            && let Some(list) = node.child_by_field_name("arguments")
        {
            let made = cpp::segments(made, self.source).join("::");
            self.cpp_construct(list, scope, &made, arguments.clone());
        }
        let target = match callee.kind() {
            "identifier" => Some(Target::Name(self.text(callee))),
            "template_function" => callee
                .child_by_field_name("name")
                .map(|name| Target::Name(self.text(name))),
            "qualified_identifier" => Some(Target::Qualified(cpp::segments(callee, self.source))),
            "field_expression" => self.cpp_chain(callee),
            _ => None,
        };
        // `::f` names the global one.
        let context = if self.text(callee).starts_with("::") {
            String::new()
        } else {
            self.cpp_prefix().to_owned()
        };
        let immediate = (callee.kind() == "lambda_expression").then(|| callee.id());
        self.call_nodes.insert(node.id(), self.calls.len());
        let target = target.map(|target| (target, self.cpp_hints(&arguments)));
        self.push_cpp_call(node, scope, target, context, immediate);
        self.cpp_arguments(node, scope, &arguments);
    }

    /// Splits `a.b()->c` into where it starts and what it goes through.
    fn cpp_chain(&self, callee: Node<'_>) -> Option<Target> {
        let arrow = |node: Node<'_>| {
            node.child_by_field_name("operator")
                .is_some_and(|op| op.kind() == "->")
        };
        let field = |node: Node<'_>| {
            node.child_by_field_name("field")
                .map(|f| cpp::segments(f, self.source).join("::"))
        };
        let count = |call: Node<'_>| {
            call.child_by_field_name("arguments")
                .map_or(0, |list| named(list).len())
        };
        let method = field(callee)?;
        let method_arrow = arrow(callee);
        let mut steps: Vec<(Step, bool)> = Vec::new();
        let mut node = callee.child_by_field_name("argument")?;
        // `(*p).f()` goes through `p` like `p->f()`.
        let mut dereferenced = false;
        let root = loop {
            match node.kind() {
                "identifier" => break Root::Variable(self.text(node)),
                "this" => break Root::This,
                "parenthesized_expression" => node = node.named_child(0)?,
                "pointer_expression" => {
                    dereferenced = true;
                    node = node.child_by_field_name("argument")?;
                }
                "subscript_expression" => {
                    steps.push((Step::Element, false));
                    node = node.child_by_field_name("argument")?;
                }
                "field_expression" => {
                    steps.push((Step::Field(field(node)?), arrow(node)));
                    node = node.child_by_field_name("argument")?;
                }
                "call_expression" => {
                    let inner = node.child_by_field_name("function")?;
                    match inner.kind() {
                        "identifier" => break Root::Call(self.text(inner), count(node)),
                        "field_expression" => {
                            steps.push((Step::Call(field(inner)?, count(node)), arrow(inner)));
                            node = inner.child_by_field_name("argument")?;
                        }
                        _ => return None,
                    }
                }
                _ => return None,
            }
        };
        steps.reverse();
        let mut target_arrow = method_arrow;
        if dereferenced {
            match steps.first_mut() {
                Some(first) => first.1 = true,
                None => target_arrow = true,
            }
        }
        Some(Target::Member {
            root,
            steps,
            method,
            arrow: target_arrow,
            label: self.text(callee),
        })
    }

    /// The qualified name that `name` refers to from `context`, if the file
    /// declares it.
    fn cpp_find(&self, context: &str, name: &str) -> Option<String> {
        enclosing(context)
            .chain(self.cpp.usings.iter().map(String::as_str))
            .map(|prefix| join(prefix, name))
            .find(|key| self.cpp.functions.contains_key(key) || self.cpp.classes.contains_key(key))
    }

    /// The types of the arguments of a call, where they are written.
    fn cpp_kinds(&self, scope: usize, call: &CppCall) -> Vec<Option<Kind>> {
        let variable = |name: &str| {
            self.cpp_variable(scope, call.class.as_deref(), name)
                .ok()
                .filter(|found| !found.wrapper && found.element.is_none())
                .map(|found| (found.name, found.pointer))
        };
        call.arguments
            .iter()
            .map(|argument| match argument {
                Argument::Known(kind) => Some(kind.clone()),
                Argument::Variable(name) => variable(name),
                Argument::Address(name) => variable(name)
                    .filter(|(_, pointer)| !pointer)
                    .map(|(name, _)| (name, true)),
                Argument::Other => None,
            })
            .collect()
    }

    /// Chooses an overload by the number of arguments and then, among those
    /// that take as many, by their written types.
    fn cpp_pick(
        &self,
        key: &str,
        arguments: &[Option<Kind>],
        label: String,
        uncertain: impl Fn(bool) -> Option<Why>,
    ) -> (CallTarget, Option<Reason>) {
        let unknown = (
            CallTarget::Unknown(Some(label.clone())),
            Some(Why::NoOverload.into()),
        );
        let Some(overloads) = self.cpp.functions.get(key) else {
            return unknown;
        };
        let count = arguments.len();
        let fitting: Vec<&Signature> = overloads
            .iter()
            .filter(|s| s.required <= count && count <= s.most)
            .collect();
        let signature = match fitting[..] {
            [only] => only,
            _ => {
                // An exact match wins over any conversion.
                let mut exact = fitting.iter().filter(|s| {
                    arguments
                        .iter()
                        .enumerate()
                        .all(|(i, argument)| argument.is_some() && s.kinds.get(i) == Some(argument))
                });
                match (exact.next(), exact.next()) {
                    (Some(only), None) => only,
                    _ => return unknown,
                }
            }
        };
        match signature.definitions[..] {
            [] => (CallTarget::External(label), Some(Why::NoDefinition.into())),
            [id] => {
                let why = uncertain(signature.is_virtual)
                    .or_else(|| (overloads.len() > 1).then_some(Why::Overload));
                (CallTarget::Local(id), why.map(Reason::from))
            }
            _ => unknown,
        }
    }

    /// Looks for a member in `class` and then in its bases.
    fn cpp_owner(&self, class: &str, member: &str, field: bool) -> Owner {
        let mut pending = vec![class.to_owned()];
        let mut seen = HashSet::new();
        let mut found = Vec::new();
        let mut unseen = false;
        while let Some(class) = pending.pop() {
            if !seen.insert(class.clone()) {
                continue;
            }
            let Some(data) = self.cpp.classes.get(&class) else {
                // Only its out-of-line methods are in the file.
                if !field && self.cpp.functions.contains_key(&join(&class, member)) {
                    found.push(class);
                } else {
                    unseen = true;
                }
                continue;
            };
            let declares = if field {
                self.scopes[data.scope].bindings.contains_key(member)
                    || self
                        .cpp
                        .types
                        .contains_key(&(data.scope, member.to_owned()))
            } else {
                self.cpp.functions.contains_key(&join(&class, member))
            };
            if declares {
                found.push(class);
                continue;
            }
            for base in &data.bases {
                match self.cpp_class(&class, base) {
                    Some(base) => pending.push(base),
                    None => unseen = true,
                }
            }
        }
        match found.len() {
            1 => Owner::In(found.remove(0)),
            0 => Owner::Missing { unseen },
            _ => Owner::Missing { unseen: true },
        }
    }

    /// Whether a derived class could replace `method` of `class`: it is virtual
    /// here or in a base, or something about the class is not known.
    fn cpp_overridable(&self, class: &str, method: &str) -> bool {
        let mut pending = vec![class.to_owned()];
        let mut seen = HashSet::new();
        while let Some(class) = pending.pop() {
            if !seen.insert(class.clone()) {
                continue;
            }
            let Some(data) = self.cpp.classes.get(&class) else {
                return true;
            };
            if self
                .cpp
                .functions
                .get(&join(&class, method))
                .is_some_and(|all| all.iter().any(|s| s.is_virtual))
            {
                return true;
            }
            for base in &data.bases {
                match self.cpp_class(&class, base) {
                    Some(base) => pending.push(base),
                    None => return true,
                }
            }
        }
        false
    }

    fn cpp_field(&self, class: &str, name: &str) -> Option<VarType> {
        let Owner::In(owner) = self.cpp_owner(class, name, true) else {
            return None;
        };
        let scope = self.cpp.classes.get(&owner)?.scope;
        self.cpp.types.get(&(scope, name.to_owned())).cloned()
    }

    /// The written result type of the function `key` called with `arguments`.
    fn cpp_result(&self, key: &str, arguments: usize) -> Option<VarType> {
        let mut fitting = self
            .cpp
            .functions
            .get(key)?
            .iter()
            .filter(|s| s.required <= arguments && arguments <= s.most);
        match (fitting.next(), fitting.next()) {
            (Some(only), None) => only.returns.clone(),
            _ => None,
        }
    }

    /// The type of a variable seen from `scope`. `Err` says whether the name
    /// is declared at all.
    fn cpp_variable(&self, scope: usize, class: Option<&str>, name: &str) -> Result<VarType, bool> {
        let declared = self.lookup(scope, name);
        let local = declared.is_some_and(|(scope, _)| scope != super::ROOT);
        // A field of a base class is closer than a global.
        if !local
            && let Some(class) = class
            && let Some(field) = self.cpp_field(class, name)
        {
            return Ok(field);
        }
        let Some((declared, binding)) = declared else {
            return Err(false);
        };
        if matches!(binding, Binding::Ambiguous) {
            return Err(true);
        }
        self.cpp
            .types
            .get(&(declared, name.to_owned()))
            .cloned()
            .ok_or(true)
    }

    fn cpp_method(
        &self,
        class: &str,
        method: &str,
        arguments: &[Option<Kind>],
        label: String,
        dynamic: bool,
    ) -> (CallTarget, Option<Reason>) {
        let Owner::In(owner) = self.cpp_owner(class, method, false) else {
            return (
                CallTarget::Unknown(Some(label)),
                Some(Why::NoSuchMethod.into()),
            );
        };
        self.cpp_pick(&join(&owner, method), arguments, label, |is_virtual| {
            (dynamic && (is_virtual || self.cpp_overridable(class, method))).then_some(Why::Virtual)
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn cpp_member(
        &self,
        scope: usize,
        call: &CppCall,
        root: &Root,
        steps: &[(Step, bool)],
        method: &str,
        arrow: bool,
        label: &str,
    ) -> (CallTarget, Option<Reason>) {
        let unknown = || {
            (
                CallTarget::Unknown(Some(label.to_owned())),
                Some(Why::UnknownType.into()),
            )
        };
        let external = || {
            (
                CallTarget::External(label.to_owned()),
                Some(Why::NotDefinedHere.into()),
            )
        };
        let class = call.class.as_deref();
        let start = match root {
            Root::Variable(name) => match self.cpp_variable(scope, class, name) {
                Ok(found) => Some(found),
                Err(false) => return external(),
                Err(true) => return unknown(),
            },
            Root::Call(name, arguments) => {
                let result = self.cpp_find(&call.context, name).and_then(|key| {
                    if self.cpp.functions.contains_key(&key) {
                        self.cpp_result(&key, *arguments)
                    } else {
                        // `Type(...).f()`.
                        Some(VarType {
                            name: key,
                            context: String::new(),
                            indirect: false,
                            wrapper: false,
                            pointer: false,
                            element: None,
                        })
                    }
                });
                match result {
                    Some(result) => Some(result),
                    None => return unknown(),
                }
            }
            Root::This => None,
        };
        // The class reached so far, and whether the object may be derived.
        let mut current = match &start {
            None => match class {
                Some(class) => (class.to_owned(), true),
                None => return unknown(),
            },
            Some(_) => (String::new(), false),
        };
        let mut pending = start;
        let accesses = steps.iter().map(|(step, a)| (Some(step), *a));
        for (step, through_arrow) in accesses.chain([(None, arrow)]) {
            if let Some(found) = pending.take() {
                // `p.reset()` is a method of the smart pointer itself.
                if found.wrapper && !through_arrow {
                    return external();
                }
                // `v[i]` and `v.at(i)` are the elements of a container.
                let accesses_element = match step {
                    Some(Step::Element) => true,
                    Some(Step::Call(name, _)) => ACCESSORS.contains(&name.as_str()),
                    _ => false,
                };
                if accesses_element && let Some(element) = found.element {
                    pending = Some(*element);
                    continue;
                }
                // `auto x = make();` names the function, not the type.
                let found = match self.cpp_class(&found.context, &found.name) {
                    Some(class) => (class, found.indirect),
                    None => match self
                        .cpp_find(&found.context, &found.name)
                        .and_then(|key| self.cpp_result(&key, 0))
                        .and_then(|r| Some((self.cpp_class(&r.context, &r.name)?, r.indirect)))
                    {
                        Some(found) => found,
                        // A type from elsewhere, such as the standard library.
                        None => return external(),
                    },
                };
                current = found;
            }
            match step {
                // An `operator[]` of the file's own is not followed.
                Some(Step::Element) => return unknown(),
                Some(Step::Field(name)) => match self.cpp_field(&current.0, name) {
                    Some(field) => pending = Some(field),
                    None => return unknown(),
                },
                Some(Step::Call(name, arguments)) => {
                    let result = match self.cpp_owner(&current.0, name, false) {
                        Owner::In(owner) => self.cpp_result(&join(&owner, name), *arguments),
                        Owner::Missing { .. } => None,
                    };
                    match result {
                        Some(result) => pending = Some(result),
                        None => return unknown(),
                    }
                }
                None => {}
            }
        }
        let kinds = self.cpp_kinds(scope, call);
        self.cpp_method(&current.0, method, &kinds, label.to_owned(), current.1)
    }

    pub(super) fn resolve_cpp(
        &self,
        scope: usize,
        call: &CppCall,
        writes: &Writes<'_>,
    ) -> (CallTarget, Option<Reason>) {
        let unknown = |name: String, why: Why| (CallTarget::Unknown(Some(name)), Some(why.into()));
        let external =
            |name: String| (CallTarget::External(name), Some(Why::NotDefinedHere.into()));
        let kinds = self.cpp_kinds(scope, call);
        let arguments = kinds.as_slice();
        match &call.target {
            Target::Name(name) => {
                // The preprocessor replaces macros before names mean anything.
                if let Some(found) = self.cpp.macros.get(name) {
                    return match found {
                        Some(id) => (CallTarget::Local(*id), None),
                        None => unknown(name.clone(), Why::DeclaredTwice),
                    };
                }
                // Variables and lambdas hide functions.
                if let Some((declared, binding)) = self.lookup(scope, name) {
                    let written = writes
                        .get(&(Some(declared), name.as_str()))
                        .map_or(&[][..], Vec::as_slice);
                    let partly =
                        |id, why, line| (CallTarget::Local(id), Some(Reason { why, line }));
                    return match (binding, written) {
                        (Binding::Function(id), []) => (CallTarget::Local(id), None),
                        (Binding::Function(id), &[(_, line), ..]) => {
                            partly(id, Why::Reassigned, line)
                        }
                        (Binding::Empty, &[(Some(id), line)]) => {
                            partly(id, Why::AssignedLater, line)
                        }
                        (Binding::Ambiguous, _) => unknown(name.clone(), Why::DeclaredTwice),
                        _ => unknown(name.clone(), Why::ValueCall),
                    };
                }
                // Members, inherited ones included, come before outer names.
                let mut unseen = false;
                if let Some(class) = &call.class
                    && !self.cpp.namespaces.contains(class)
                {
                    match self.cpp_owner(class, name, false) {
                        Owner::In(owner) => {
                            return self.cpp_pick(
                                &join(&owner, name),
                                arguments,
                                name.clone(),
                                |is_virtual| {
                                    (is_virtual || self.cpp_overridable(class, name))
                                        .then_some(Why::Virtual)
                                },
                            );
                        }
                        Owner::Missing { unseen: u } => unseen = u,
                    }
                }
                let Some(mut key) = self.cpp_find(&call.context, name) else {
                    return external(name.clone());
                };
                // A class name builds an object.
                if !self.cpp.functions.contains_key(&key) {
                    key = join(&key, name);
                }
                self.cpp_pick(&key, arguments, name.clone(), |_| {
                    unseen.then_some(Why::IncompleteClass)
                })
            }
            Target::Member {
                root,
                steps,
                method,
                arrow,
                label,
            } => self.cpp_member(scope, call, root, steps, method, *arrow, label),
            Target::Construct(class) => {
                let key = join(class, last_part(class));
                self.cpp_pick(&key, arguments, class.clone(), |_| None)
            }
            Target::Qualified(parts) => {
                let path = parts.join("::");
                if let Some(mut key) = self.cpp_find(&call.context, &path) {
                    if !self.cpp.functions.contains_key(&key)
                        && let Some(last) = parts.last()
                    {
                        key = join(&key, last);
                    }
                    return self.cpp_pick(&key, arguments, path, |_| None);
                }
                // `Derived::f` or `Base::f` for an inherited member.
                if let Some((method, class)) = parts.split_last()
                    && let Some(class) = self.cpp_class(&call.context, &class.join("::"))
                {
                    return self.cpp_method(&class, method, arguments, path, false);
                }
                external(path)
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
