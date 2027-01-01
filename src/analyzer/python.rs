//! Python function extraction and syntax helpers.

use tree_sitter::Node;

use super::{
    SourceLocation,
    functions::{owner, text},
};
use crate::models::{FunctionInfo, FunctionKind};

/// The class containing a method, including decorated methods.
pub(super) fn containing_class(mut node: Node<'_>) -> Option<Node<'_>> {
    if let Some(parent) = node.parent()
        && parent.kind() == "decorated_definition"
    {
        node = parent;
    }
    let block = node.parent()?;
    let class = block.parent()?;
    (block.kind() == "block" && class.kind() == "class_definition").then_some(class)
}

pub(super) fn extract(node: Node<'_>, source: &str, id: usize) -> Option<FunctionInfo> {
    if !node.is_named() {
        return None;
    }
    let (kind, name) = match node.kind() {
        "function_definition" => {
            let name = text(node.child_by_field_name("name")?, source);
            match containing_class(node) {
                Some(class) => {
                    let class = text(class.child_by_field_name("name")?, source);
                    (FunctionKind::ClassMethod, Some(format!("{class}.{name}")))
                }
                None => (FunctionKind::Declaration, Some(name)),
            }
        }
        "lambda" => {
            let name = lambda_binding(node).map(|name| text(name, source));
            (FunctionKind::Lambda, name)
        }
        _ => return None,
    };
    let location = SourceLocation::of(node);
    let anonymous = name.is_none();
    let name = name.unwrap_or_else(|| {
        format!(
            "anonymous@{}:{}",
            location.start_line, location.start_column
        )
    });
    let parameters = node
        .child_by_field_name("parameters")
        .map_or_else(Vec::new, |list| {
            let mut cursor = list.walk();
            list.named_children(&mut cursor)
                .filter(|child| child.kind() != "comment")
                .map(|child| text(child, source))
                .collect()
        });
    Some(FunctionInfo {
        id,
        name,
        kind,
        parameters,
        location,
        returns: Vec::new(),
        parameter_uses: Vec::new(),
        anonymous,
        partial: false,
    })
}

/// The simple name assigned a lambda, allowing surrounding parentheses.
pub(super) fn lambda_binding(node: Node<'_>) -> Option<Node<'_>> {
    let (parent, value) = owner(node)?;
    if parent.kind() != "assignment" || parent.child_by_field_name("right") != Some(value) {
        return None;
    }
    parent
        .child_by_field_name("left")
        .filter(|name| name.kind() == "identifier")
}

/// Names introduced by a Python parameter or assignment target.
pub(super) fn names(node: Node<'_>) -> Vec<Node<'_>> {
    let mut pending = vec![node];
    let mut names = Vec::new();
    while let Some(node) = pending.pop() {
        match node.kind() {
            "identifier" => names.push(node),
            "default_parameter" | "typed_default_parameter" => {
                pending.extend(node.child_by_field_name("name"));
            }
            "typed_parameter" => {
                let mut cursor = node.walk();
                pending.extend(
                    node.named_children(&mut cursor)
                        .filter(|n| n.kind() != "type"),
                );
            }
            "list_splat_pattern"
            | "dictionary_splat_pattern"
            | "tuple_pattern"
            | "list_pattern"
            | "pattern_list"
            | "expression_list"
            | "tuple"
            | "list" => {
                let mut cursor = node.walk();
                let children: Vec<_> = node.named_children(&mut cursor).collect();
                pending.extend(children.into_iter().rev());
            }
            _ => {}
        }
    }
    names
}

/// A positional parameter can receive an instance or class as its first value.
pub(super) fn positional_parameter(node: Node<'_>) -> bool {
    match node.kind() {
        "identifier" | "default_parameter" | "typed_default_parameter" => true,
        "typed_parameter" => node
            .named_child(0)
            .is_some_and(|n| n.kind() == "identifier"),
        _ => false,
    }
}

/// Detects the standard static and class method decorators.
pub(super) fn method_mode(node: Node<'_>, source: &str) -> (bool, bool) {
    let Some(parent) = node.parent().filter(|p| p.kind() == "decorated_definition") else {
        return (false, false);
    };
    let mut cursor = parent.walk();
    let mut static_method = false;
    let mut class_method = false;
    for decorator in parent
        .named_children(&mut cursor)
        .filter(|n| n.kind() == "decorator")
    {
        match text(decorator, source).as_str() {
            "@staticmethod" => static_method = true,
            "@classmethod" => class_method = true,
            _ => {}
        }
    }
    (static_method, class_method)
}
