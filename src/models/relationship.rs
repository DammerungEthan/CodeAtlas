//! Relationships found between parts of the analyzed source.

use crate::i18n::tr;
use std::fmt;

use crate::analyzer::SourceLocation;

/// How much static evidence supports a relationship.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confidence {
    Resolved,
    Partial,
    Unresolved,
}

impl fmt::Display for Confidence {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Resolved => tr("resolved", "resuelta"),
            Self::Partial => tr("partial", "parcial"),
            Self::Unresolved => tr("unresolved", "sin resolver"),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallTarget {
    /// A function defined in the analyzed file.
    Local(usize),
    /// A name the file does not define: a global or an import.
    External(String),
    /// Defined locally, but what it refers to cannot be established.
    /// The name is absent for computed or otherwise dynamic callees.
    Unknown(Option<String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallSite {
    /// Innermost enclosing function; `None` for top-level code.
    pub caller: Option<usize>,
    pub target: CallTarget,
    pub confidence: Confidence,
    pub location: SourceLocation,
}

/// A value moving between calls. Indices refer to `Analysis::calls`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowKind {
    /// The result of one call is an argument of another.
    Value { producer: usize, consumer: usize },
    /// A parameter of `function` is passed on as an argument.
    Parameter { function: usize, consumer: usize },
    /// A call's result goes back to its caller, which uses it.
    Return { call: usize },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Flow {
    pub kind: FlowKind,
    pub variable: Option<String>,
    pub location: SourceLocation,
    pub confidence: Confidence,
}
