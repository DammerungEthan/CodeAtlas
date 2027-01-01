//! Description of a function found in the analyzed source.

use std::fmt;

use crate::analyzer::SourceLocation;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FunctionKind {
    Declaration,
    Expression,
    Arrow,
    ClassMethod,
    ObjectMethod,
}

impl fmt::Display for FunctionKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Declaration => "function declaration",
            Self::Expression => "function expression",
            Self::Arrow => "arrow function",
            Self::ClassMethod => "class method",
            Self::ObjectMethod => "object method",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionInfo {
    pub id: usize,
    pub name: String,
    pub kind: FunctionKind,
    /// Parameters as written, including defaults and destructuring patterns.
    pub parameters: Vec<String>,
    pub location: SourceLocation,
    /// The name was generated from the source location.
    pub anonymous: bool,
    /// The function overlaps a syntax error, so its data may be incomplete.
    pub partial: bool,
}
