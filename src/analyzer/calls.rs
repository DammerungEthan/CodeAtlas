//! Collects calls and resolves names using language-specific scopes.
//!
//! The syntax walk records scopes, bindings and calls; calls are resolved
//! afterwards so that hoisting and later reassignments are taken into account.

use std::collections::{HashMap, HashSet};

use tree_sitter::Node;

use super::{
    Language, SourceLocation,
    data_flow::{Sink, ValueWrite},
    functions,
};
use crate::models::{
    CallSite, CallTarget, Confidence, Flow, FunctionInfo, ParameterUse, ReturnInfo,
};

/// Index of the program scope.
const ROOT: usize = 0;

mod cpp;
mod python;

#[derive(Clone, Copy)]
enum PythonRedirect {
    Global,
    Nonlocal,
}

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
    /// A dotted path that is never resolved, such as `a.b.c`.
    Path(String),
    Dynamic,
    Cpp(cpp::CppCall),
}

pub(super) struct Collector<'s> {
    source: &'s str,
    pub(super) language: Language,
    pub(super) scopes: Vec<Scope>,
    /// Python scopes become active at the body, after default values and bases.
    python_bodies: HashMap<usize, usize>,
    python_classes: HashSet<usize>,
    python_functions: HashSet<usize>,
    python_redirects: HashMap<usize, HashMap<String, PythonRedirect>>,
    python_definitions: HashMap<(usize, String), usize>,
    python_wildcards: HashMap<usize, Vec<usize>>,
    /// Parent label information for the iterative Python walk.
    python_parents: Vec<(usize, Option<usize>, bool)>,
    cpp: cpp::Symbols,
    /// Macro nodes of the file and the ids of their functions.
    macro_ids: HashMap<usize, usize>,
    /// Open scopes as `(syntax depth, scope index)`.
    open: Vec<(usize, usize)>,
    /// `(scope, name, assigned function)` for every reassignment.
    assignments: Vec<(usize, String, Option<usize>)>,
    /// Methods by `(container, name, static)`; `None` marks duplicates.
    members: HashMap<(usize, String, bool), Option<usize>>,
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
    pub(super) fn new(source: &'s str, language: Language) -> Self {
        Self {
            source,
            language,
            scopes: vec![Scope {
                parent: None,
                var_scope: ROOT,
                bindings: HashMap::new(),
                function: None,
                this: None,
            }],
            python_bodies: HashMap::new(),
            python_classes: HashSet::new(),
            python_functions: HashSet::new(),
            python_redirects: HashMap::new(),
            python_definitions: HashMap::new(),
            python_wildcards: HashMap::new(),
            python_parents: Vec::new(),
            cpp: cpp::Symbols::default(),
            macro_ids: HashMap::new(),
            open: Vec::new(),
            assignments: Vec::new(),
            members: HashMap::new(),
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
        if self.language == Language::Python {
            self.enter_python(node, depth, function);
            return;
        }
        if self.language == Language::Cpp {
            if let Some(id) = function
                && node.kind() == "preproc_function_def"
            {
                self.macro_ids.insert(node.id(), id);
                self.enter_cpp(node, depth, None);
                return;
            }
            self.enter_cpp(node, depth, function);
            return;
        }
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
            "class_declaration" => {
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
                if node.kind() == "assignment_expression"
                    && let Some(left) = node.child_by_field_name("left")
                    && let Some(right) = node.child_by_field_name("right")
                {
                    self.value_write(scope, scope, left, right, false);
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
                    for argument in arguments.named_children(&mut cursor) {
                        let sources = self.sources(argument, scope);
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

    /// Closes the scope opened by the node at `depth`, if any.
    pub(super) fn leave(&mut self, depth: usize) {
        if self
            .python_parents
            .last()
            .is_some_and(|(d, _, _)| *d == depth)
        {
            self.python_parents.pop();
        }
        self.leave_cpp(depth);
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
                // Accessors are read as properties, never called by name.
                if !has_token(node, "get")
                    && !has_token(node, "set")
                    && let Some(name) = node.child_by_field_name("name")
                {
                    self.add_member(container.id(), self.text(name), is_static, id);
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
                    self.assignments.push((outer, self.text(left), Some(id)));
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

    fn add_member(&mut self, container: usize, name: String, is_static: bool, id: usize) {
        self.members
            .entry((container, name, is_static))
            .and_modify(|existing| *existing = None)
            .or_insert(Some(id));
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
                    _ if is_path(object) => Callee::Path(self.text(node)),
                    _ => Callee::Dynamic,
                }
            }
            _ => Callee::Dynamic,
        }
    }

    pub(super) fn text(&self, node: Node<'_>) -> String {
        functions::text(node, self.source)
    }

    /// Scope that declares `name` as seen from `scope`.
    pub(super) fn lookup(&self, mut scope: usize, name: &str) -> Option<(usize, Binding)> {
        loop {
            if let Some(redirect) = self
                .python_redirects
                .get(&scope)
                .and_then(|names| names.get(name))
            {
                scope = match redirect {
                    PythonRedirect::Global if scope != ROOT => ROOT,
                    PythonRedirect::Global => return None,
                    PythonRedirect::Nonlocal => self.python_nonlocal_scope(scope, name)?,
                };
                continue;
            }
            if let Some(&binding) = self.scopes[scope].bindings.get(name) {
                return Some((scope, binding));
            }
            scope = self.scopes[scope].parent?;
        }
    }

    /// Find the nearest enclosing function that actually binds a nonlocal name.
    fn python_nonlocal_scope(&self, scope: usize, name: &str) -> Option<usize> {
        let mut parent = self.scopes[scope].parent;
        while let Some(index) = parent {
            let redirected = self
                .python_redirects
                .get(&index)
                .is_some_and(|names| names.contains_key(name));
            if self.python_functions.contains(&index)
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
        self.python_redirects
            .get(&scope)
            .is_some_and(|names| names.contains_key(name))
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
        self.name_cpp(functions);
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

    fn resolve(
        &self,
        call: &PendingCall,
        writes: &HashMap<(Option<usize>, &str), Vec<Option<usize>>>,
    ) -> (CallTarget, Confidence) {
        let unknown = |name: Option<String>| (CallTarget::Unknown(name), Confidence::Unresolved);
        let external = |name: String| (CallTarget::External(name), Confidence::Unresolved);
        // Property values can change at run time, so members are never certain.
        let member = |container: usize, property: &str, is_static: bool, label: String| match self
            .members
            .get(&(container, property.to_owned(), is_static))
        {
            Some(&Some(id)) => (CallTarget::Local(id), Confidence::Partial),
            _ => unknown(Some(label)),
        };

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
                let definition = found.and_then(|(scope, _)| {
                    self.python_definitions.get(&(scope, name.clone())).copied()
                });
                if self.language == Language::Python
                    && found.is_some_and(|(scope, _)| scope == call.scope)
                    && definition.is_some_and(|end| call.position < end)
                {
                    return unknown(Some(name.clone()));
                }
                let wildcard_may_replace = self.language == Language::Python
                    && found.is_some_and(|(scope, _)| {
                        self.python_wildcards.get(&scope).is_some_and(|imports| {
                            imports.iter().any(|&position| {
                                definition.is_none_or(|end| position > end)
                                    && (scope != call.scope || position < call.position)
                            })
                        })
                    });
                match found.map(|(_, binding)| binding) {
                    Some(Binding::Function(id)) if written.is_empty() && !wildcard_may_replace => {
                        (CallTarget::Local(id), Confidence::Resolved)
                    }
                    Some(Binding::Function(id) | Binding::Decorated(id)) => {
                        (CallTarget::Local(id), Confidence::Partial)
                    }
                    Some(Binding::Empty) | None if let Some(id) = assigned => {
                        (CallTarget::Local(id), Confidence::Partial)
                    }
                    None | Some(Binding::Import) => external(name.clone()),
                    Some(_) => unknown(Some(name.clone())),
                }
            }
            Callee::Member { object, property } => {
                let label = format!("{object}.{property}");
                let found = self.lookup(call.scope, object);
                if self.language == Language::Python
                    && found.is_some_and(|(scope, _)| {
                        writes.contains_key(&(Some(scope), object.as_str()))
                    })
                {
                    return unknown(Some(label));
                }
                // A Python class does not exist before its definition runs.
                if self.language == Language::Python
                    && found.is_some_and(|(scope, _)| {
                        scope == call.scope
                            && self
                                .python_definitions
                                .get(&(scope, object.clone()))
                                .is_some_and(|&end| call.position < end)
                    })
                {
                    return unknown(Some(label));
                }
                match found.map(|(_, binding)| binding) {
                    Some(Binding::Object(node)) => member(node, property, false, label),
                    Some(Binding::Class(node)) => member(node, property, true, label),
                    Some(Binding::Instance(node, _)) => member(node, property, false, label),
                    Some(Binding::ClassReceiver(node, _)) => member(node, property, true, label),
                    None | Some(Binding::Import) => external(label),
                    Some(_) => unknown(Some(label)),
                }
            }
            Callee::ThisMember(property) => {
                let label = format!("this.{property}");
                match self.scopes[call.scope].this {
                    Some((container, is_static)) => member(container, property, is_static, label),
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

pub(super) fn unparenthesized(mut node: Node<'_>) -> Node<'_> {
    while node.kind() == "parenthesized_expression" {
        let Some(inner) = node.named_child(0) else {
            break;
        };
        node = inner;
    }
    node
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
