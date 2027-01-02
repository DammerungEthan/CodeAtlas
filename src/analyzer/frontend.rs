//! What each analyzed language has to provide. Shared code asks these
//! questions instead of checking which language it is reading.

use std::{borrow::Cow, collections::HashMap};

use tree_sitter::Node;

use super::calls::Collector;
use crate::models::FunctionInfo;

/// Reassignments by `(declaring scope, name)`: the assigned function, if it is
/// one, and the line, unless it is in a header.
pub(super) type Writes<'a> = HashMap<(Option<usize>, &'a str), Vec<(Option<usize>, Option<usize>)>>;

/// Where a scope sends a name instead of declaring it.
pub(super) enum Redirect {
    /// To be looked up from another scope.
    To(usize),
    /// It cannot be declared anywhere.
    Nowhere,
}

pub(super) trait Frontend: Sync {
    fn grammar(&self) -> tree_sitter::Language;

    /// Rewrites the sources before parsing, keeping every line and column.
    /// Only languages with headers keep them.
    fn prepare<'a>(&self, source: &'a str, _headers: &[String]) -> (Cow<'a, str>, Vec<String>) {
        (Cow::Borrowed(source), Vec::new())
    }

    /// The description of `node` if it is a function.
    fn extract(&self, node: Node<'_>, source: &str, id: usize) -> Option<FunctionInfo>;

    /// Records the scopes, names and calls of a node, visited in pre-order.
    /// `function` is set when the node is one.
    fn enter(
        &self,
        collector: &mut Collector<'_>,
        node: Node<'_>,
        depth: usize,
        function: Option<usize>,
    );

    /// Forgets what was opened at `depth`. Open scopes close by themselves.
    fn leave(&self, _collector: &mut Collector<'_>, _depth: usize) {}

    fn redirect(&self, _collector: &Collector<'_>, _scope: usize, _name: &str) -> Option<Redirect> {
        None
    }

    /// Whether a call in `scope` runs before `name`, declared in `declared`,
    /// exists.
    fn used_too_early(
        &self,
        _collector: &Collector<'_>,
        _declared: usize,
        _scope: usize,
        _position: usize,
        _name: &str,
    ) -> bool {
        false
    }

    /// Whether something unnamed, such as a wildcard import, may have replaced
    /// the function `name`.
    fn may_be_replaced(
        &self,
        _collector: &Collector<'_>,
        _declared: usize,
        _scope: usize,
        _position: usize,
        _name: &str,
    ) -> bool {
        false
    }

    /// Whether a member call on a reassigned name says nothing about it.
    fn reassignment_hides_members(&self) -> bool {
        false
    }

    /// The branches of a conditional expression, if `node` is one.
    fn branches<'t>(&self, node: Node<'t>) -> Option<Vec<Node<'t>>>;

    /// Whether `a || b` evaluates to one of its operands.
    fn logical_operators_keep_values(&self) -> bool {
        true
    }

    /// Completes what was found once everything has been read.
    fn describe(&self, _collector: &Collector<'_>, _functions: &mut [FunctionInfo]) {}
}
