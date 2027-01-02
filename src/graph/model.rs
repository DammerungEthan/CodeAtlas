//! Graph of functions and their relationships.

use crate::i18n::tr;
use std::fmt;

use petgraph::graph::DiGraph;

use crate::{
    analyzer::SourceLocation,
    models::{Confidence, Reason},
};

/// One edge per relationship site, so parallel edges are expected.
pub type CodeGraph = DiGraph<Node, Edge>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeCategory {
    Function,
    Method,
    /// A function-like macro, replaced before compilation.
    Macro,
    /// Top-level code of the file.
    EntryPoint,
    /// A callee that could not be tied to a function in the file.
    External,
}

impl fmt::Display for NodeCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Function => tr("function", "función"),
            Self::Method => tr("method", "método"),
            Self::Macro => tr("macro", "macro"),
            Self::EntryPoint => tr("entry point", "punto de entrada"),
            Self::External => tr("external", "externo"),
        })
    }
}

#[derive(Debug, Clone)]
pub struct Node {
    pub name: String,
    pub category: NodeCategory,
    pub parameters: Vec<String>,
    /// Returned expressions as written.
    pub returns: Vec<String>,
    /// Absent for entry points and external callees.
    pub location: Option<SourceLocation>,
    pub partial: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EdgeKind {
    Call,
    DataFlow,
    /// A result going from the callee back to its caller.
    Return,
}

#[derive(Debug, Clone)]
pub struct Edge {
    pub kind: EdgeKind,
    /// Variable or parameter carrying the value.
    pub variable: Option<String>,
    pub location: SourceLocation,
    pub confidence: Confidence,
    pub reason: Option<Reason>,
}
