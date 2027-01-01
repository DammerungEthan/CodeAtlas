//! Recognizes function-like constructs and extracts their signature.

use tree_sitter::Node;

use super::SourceLocation;
use crate::models::{FunctionInfo, FunctionKind};

/// Returns the description of `node` if it is a function.
pub(super) fn extract(node: Node<'_>, source: &str, id: usize) -> Option<FunctionInfo> {
    // Anonymous tokens such as the `function` keyword share kind names.
    if !node.is_named() {
        return None;
    }
    let mut kind = match node.kind() {
        "function_declaration" | "generator_function_declaration" => FunctionKind::Declaration,
        "function_expression" | "generator_function" => FunctionKind::Expression,
        "arrow_function" => FunctionKind::Arrow,
        "method_definition" => FunctionKind::ObjectMethod,
        _ => return None,
    };

    let name = match node.kind() {
        "method_definition" => {
            let mut name = text(node.child_by_field_name("name")?, source);
            if let Some(accessor) = accessor(node) {
                name = format!("{accessor} {name}");
            }
            let container = node.parent()?;
            if container.kind() == "class_body" {
                kind = FunctionKind::ClassMethod;
                Some(qualify(container.parent()?, name, source))
            } else {
                Some(qualify_object(container, name, source))
            }
        }
        "function_declaration" | "generator_function_declaration" => {
            Some(text(node.child_by_field_name("name")?, source))
        }
        _ => binding_name(node, source, &mut kind).or_else(|| {
            node.child_by_field_name("name")
                .map(|name| text(name, source))
        }),
    };

    let location = SourceLocation::of(node);
    let anonymous = name.is_none();
    let name = name.unwrap_or_else(|| {
        format!(
            "anonymous@{}:{}",
            location.start_line, location.start_column
        )
    });

    Some(FunctionInfo {
        id,
        name,
        kind,
        parameters: parameters(node, source),
        location,
        returns: Vec::new(),
        parameter_uses: Vec::new(),
        anonymous,
        partial: false,
    })
}

/// Name given to a function expression or arrow by whatever it is assigned to.
fn binding_name(node: Node<'_>, source: &str, kind: &mut FunctionKind) -> Option<String> {
    let (parent, value) = owner(node)?;
    let is_value = |field| parent.child_by_field_name(field) == Some(value);
    match parent.kind() {
        "variable_declarator" if is_value("value") => {
            let name = parent.child_by_field_name("name")?;
            (name.kind() == "identifier").then(|| text(name, source))
        }
        "assignment_expression" if is_value("right") => {
            Some(text(parent.child_by_field_name("left")?, source))
        }
        "pair" if is_value("value") => {
            *kind = FunctionKind::ObjectMethod;
            let key = text(parent.child_by_field_name("key")?, source);
            Some(qualify_object(parent.parent()?, key, source))
        }
        "field_definition" if is_value("value") => {
            *kind = FunctionKind::ClassMethod;
            let property = text(parent.child_by_field_name("property")?, source);
            Some(qualify(parent.parent()?.parent()?, property, source))
        }
        _ => None,
    }
}

/// First ancestor that is not a parenthesis, plus the child leading to `node`.
pub(super) fn owner(node: Node<'_>) -> Option<(Node<'_>, Node<'_>)> {
    let mut value = node;
    let mut parent = node.parent()?;
    while parent.kind() == "parenthesized_expression" {
        value = parent;
        parent = parent.parent()?;
    }
    Some((parent, value))
}

/// Prefixes a member with its class name, when the class has one.
fn qualify(class: Node<'_>, member: String, source: &str) -> String {
    let name = class
        .child_by_field_name("name")
        .map(|name| text(name, source))
        .or_else(|| binding_name(class, source, &mut FunctionKind::Expression));
    match name {
        Some(class) => format!("{class}.{member}"),
        None => member,
    }
}

/// Prefixes a member with the variable holding its object literal, if any.
fn qualify_object(object: Node<'_>, member: String, source: &str) -> String {
    match binding_name(object, source, &mut FunctionKind::Expression) {
        Some(object) => format!("{object}.{member}"),
        None => member,
    }
}

fn accessor(method: Node<'_>) -> Option<&'static str> {
    let mut cursor = method.walk();
    method
        .children(&mut cursor)
        .find_map(|child| match child.kind() {
            "get" => Some("get"),
            "set" => Some("set"),
            _ => None,
        })
}

fn parameters(function: Node<'_>, source: &str) -> Vec<String> {
    if let Some(single) = function.child_by_field_name("parameter") {
        return vec![text(single, source)];
    }
    let Some(list) = function.child_by_field_name("parameters") else {
        return Vec::new();
    };
    let mut cursor = list.walk();
    list.named_children(&mut cursor)
        .filter(|child| child.kind() != "comment")
        .map(|child| text(child, source))
        .collect()
}

/// Source text of a node with whitespace collapsed to keep it on one line.
pub(super) fn text(node: Node<'_>, source: &str) -> String {
    let raw = source.get(node.byte_range()).unwrap_or_default();
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}
