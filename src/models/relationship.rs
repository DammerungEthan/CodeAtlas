//! Relationships found between parts of the analyzed source.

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
            Self::Resolved => "resolved",
            Self::Partial => "partial",
            Self::Unresolved => "unresolved",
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
