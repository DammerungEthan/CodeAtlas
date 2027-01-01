//! C++ function extraction and declarator helpers.

use tree_sitter::Node;

use super::{
    SourceLocation,
    functions::{owner, text},
};
use crate::models::{FunctionInfo, FunctionKind};

/// The parameters and overload information of one declared signature.
pub(super) struct Shape {
    /// Parameter types without names or defaults, to tell overloads apart.
    pub types: Vec<String>,
    /// Arguments a call has to give, and the most it can give.
    pub required: usize,
    pub most: usize,
}

pub(super) fn named(node: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .filter(|child| child.kind() != "comment")
        .collect()
}

/// The part of a declarator that has the parameter list.
pub(super) fn function_declarator(mut node: Node<'_>) -> Option<Node<'_>> {
    loop {
        node = match node.kind() {
            "function_declarator" => {
                match node.child_by_field_name("declarator") {
                    // A function returning a function pointer nests two.
                    Some(inner) if inner.kind() == "parenthesized_declarator" => inner,
                    _ => return Some(node),
                }
            }
            "operator_cast" => return Some(node),
            "pointer_declarator"
            | "reference_declarator"
            | "parenthesized_declarator"
            | "attributed_declarator" => node
                .child_by_field_name("declarator")
                .or_else(|| named(node).pop())?,
            _ => return None,
        };
    }
}

/// `a::B::f` as its parts, without template arguments.
pub(super) fn segments(mut node: Node<'_>, source: &str) -> Vec<String> {
    let mut parts = Vec::new();
    loop {
        match node.kind() {
            "qualified_identifier" => {
                if let Some(scope) = node.child_by_field_name("scope") {
                    let scope = scope.child_by_field_name("name").unwrap_or(scope);
                    parts.push(text(scope, source));
                }
                match node.child_by_field_name("name") {
                    Some(name) => node = name,
                    None => return parts,
                }
            }
            "template_function" | "template_type" | "template_method" => {
                match node.child_by_field_name("name") {
                    Some(name) => node = name,
                    None => return parts,
                }
            }
            "nested_namespace_specifier" => {
                parts.extend(
                    text(node, source)
                        .split("::")
                        .map(|part| part.trim().trim_start_matches("inline ").to_owned()),
                );
                return parts;
            }
            _ => {
                parts.push(text(node, source));
                return parts;
            }
        }
    }
}

/// Name parts of a function definition or prototype.
pub(super) fn declared_name(declarator: Node<'_>, source: &str) -> Vec<String> {
    if declarator.kind() == "operator_cast" {
        let to = declarator
            .child_by_field_name("type")
            .map_or_else(String::new, |n| text(n, source));
        return vec![format!("operator {to}")];
    }
    declarator
        .child_by_field_name("declarator")
        .map_or_else(Vec::new, |name| segments(name, source))
}

/// The parameter declarations of a function declarator or lambda.
pub(super) fn parameter_nodes(declarator: Node<'_>) -> Vec<Node<'_>> {
    let list = declarator.child_by_field_name("parameters").or_else(|| {
        declarator
            .child_by_field_name("declarator")?
            .child_by_field_name("parameters")
    });
    let Some(list) = list else {
        return Vec::new();
    };
    let mut cursor = list.walk();
    list.children(&mut cursor)
        .filter(|child| (child.is_named() && child.kind() != "comment") || child.kind() == "...")
        .collect()
}

/// The identifier a declarator introduces, and whether it is a pointer or a
/// reference.
pub(super) fn declarator_name(mut node: Node<'_>) -> Option<(Node<'_>, bool)> {
    let mut indirect = false;
    loop {
        node = match node.kind() {
            "identifier" | "field_identifier" => return Some((node, indirect)),
            "pointer_declarator" | "reference_declarator" => {
                indirect = true;
                node.child_by_field_name("declarator")
                    .or_else(|| named(node).pop())?
            }
            "array_declarator"
            | "function_declarator"
            | "init_declarator"
            | "parenthesized_declarator"
            | "attributed_declarator"
            | "variadic_declarator" => node
                .child_by_field_name("declarator")
                .or_else(|| named(node).pop())?,
            _ => return None,
        };
    }
}

pub(super) fn shape(declarator: Node<'_>, source: &str) -> Shape {
    let mut shape = Shape {
        types: Vec::new(),
        required: 0,
        most: 0,
    };
    for parameter in parameter_nodes(declarator) {
        if matches!(parameter.kind(), "..." | "variadic_parameter") {
            shape.types.push("...".to_owned());
            shape.most = usize::MAX;
            continue;
        }
        let end = parameter
            .child_by_field_name("default_value")
            .map_or(parameter.end_byte(), |value| value.start_byte());
        let name = parameter
            .child_by_field_name("declarator")
            .and_then(declarator_name)
            .map(|(name, _)| name.byte_range());
        let mut kind = String::new();
        let (from, to) = name.map_or((end, end), |range| (range.start, range.end));
        for range in [parameter.start_byte()..from.min(end), to..end] {
            kind.extend(
                source
                    .get(range)
                    .unwrap_or_default()
                    .chars()
                    .filter(|c| !c.is_whitespace() && *c != '='),
            );
        }
        if kind == "void" && name_is_absent(parameter) {
            continue;
        }
        match parameter.kind() {
            "variadic_parameter_declaration" => shape.most = usize::MAX,
            "optional_parameter_declaration" => shape.most = shape.most.saturating_add(1),
            _ => {
                shape.required += 1;
                shape.most = shape.most.saturating_add(1);
            }
        }
        shape.types.push(kind);
    }
    shape
}

fn name_is_absent(parameter: Node<'_>) -> bool {
    parameter.child_by_field_name("declarator").is_none()
}

/// The declarator of a definition that has a body.
pub(super) fn definition_declarator(node: Node<'_>) -> Option<Node<'_>> {
    // `= default` and `= delete` have no body to show.
    node.child_by_field_name("body")?;
    function_declarator(node.child_by_field_name("declarator")?)
}

/// The name a lambda is stored in, if it is stored in a simple one.
pub(super) fn lambda_binding(node: Node<'_>) -> Option<(Node<'_>, Node<'_>)> {
    let (parent, value) = owner(node)?;
    let (name, field) = match parent.kind() {
        "init_declarator" => (parent.child_by_field_name("declarator")?, "value"),
        "assignment_expression" => (parent.child_by_field_name("left")?, "right"),
        _ => return None,
    };
    (parent.child_by_field_name(field) == Some(value) && name.kind() == "identifier")
        .then_some((parent, name))
}

pub(super) fn extract(node: Node<'_>, source: &str, id: usize) -> Option<FunctionInfo> {
    if !node.is_named() {
        return None;
    }
    let (kind, name, declarator) = match node.kind() {
        "function_definition" => {
            let declarator = definition_declarator(node)?;
            // The collector adds the enclosing namespaces and classes.
            let name = declared_name(declarator, source).join("::");
            (FunctionKind::Declaration, Some(name), Some(declarator))
        }
        "lambda_expression" => (
            FunctionKind::Lambda,
            lambda_binding(node).map(|(_, name)| text(name, source)),
            node.child_by_field_name("declarator"),
        ),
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
    let parameters: Vec<String> = declarator.map_or_else(Vec::new, |declarator| {
        parameter_nodes(declarator)
            .into_iter()
            .map(|parameter| text(parameter, source))
            .filter(|parameter| parameter != "void")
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
