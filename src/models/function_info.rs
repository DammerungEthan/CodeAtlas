//! Description of a function found in the analyzed source.

use crate::i18n::tr;
use std::fmt;

use crate::analyzer::SourceLocation;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FunctionKind {
    Declaration,
    Expression,
    Arrow,
    Lambda,
    /// A function-like C or C++ macro.
    Macro,
    ClassMethod,
    ObjectMethod,
}

impl fmt::Display for FunctionKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Declaration => tr("function declaration", "declaración de función"),
            Self::Expression => tr("function expression", "expresión de función"),
            Self::Arrow => tr("arrow function", "función flecha"),
            Self::Lambda => tr("lambda", "lambda"),
            Self::Macro => tr("macro", "macro"),
            Self::ClassMethod => tr("class method", "método de clase"),
            Self::ObjectMethod => tr("object method", "método de objeto"),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReturnKind {
    Literal,
    Identifier,
    Binary,
    Call,
    Conditional,
    Other,
}

/// A returned expression. Its run-time value is not inferred.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReturnInfo {
    /// The expression as written, possibly shortened.
    pub summary: String,
    pub kind: ReturnKind,
    pub location: SourceLocation,
}

/// Lines on which a parameter (or a destructured part of one) is read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParameterUse {
    pub name: String,
    pub lines: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionInfo {
    pub id: usize,
    pub name: String,
    pub kind: FunctionKind,
    /// Parameters as written, including defaults and destructuring patterns.
    pub parameters: Vec<String>,
    pub location: SourceLocation,
    /// `return` statements with a value, and expression-bodied arrows.
    pub returns: Vec<ReturnInfo>,
    pub parameter_uses: Vec<ParameterUse>,
    /// The name was generated from the source location.
    pub anonymous: bool,
    /// The function overlaps a syntax error, so its data may be incomplete.
    pub partial: bool,
}
