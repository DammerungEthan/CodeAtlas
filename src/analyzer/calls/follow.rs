//! Calls that need one more step than a scope lookup: a function held in a
//! variable, a method of an object built earlier, and inherited methods.
//! None of it is certain, so it is never reported as resolved.

use tree_sitter::Node;

use super::{Binding, Collector, unparenthesized};
use crate::analyzer::frontend::Writes;
use crate::models::{CallTarget, Reason, Why};

/// Bounds chains of aliases and base classes, including circular ones.
const MAX_STEPS: usize = 8;

/// What a variable was initialized with.
pub(super) enum Held {
    /// Another name, as in `handler = load`.
    Name(String),
    /// An instance, as in `new Store()` or `Store()`.
    InstanceOf(String),
}

pub(super) struct Origin {
    held: Held,
    /// Where the value is evaluated.
    scope: usize,
    position: usize,
    line: usize,
}

impl Collector<'_> {
    /// Remembers the initial value of the variable `name` declared in `target`.
    pub(super) fn hold(&mut self, target: usize, scope: usize, name: Node<'_>, value: Node<'_>) {
        let value = unparenthesized(value);
        // `Store()` in Python, `new Store()` in JavaScript.
        let built = match value.kind() {
            "call" => value.child_by_field_name("function"),
            "new_expression" => value.child_by_field_name("constructor"),
            _ => None,
        };
        let held = match built {
            Some(class) if class.kind() == "identifier" => Held::InstanceOf(self.text(class)),
            None if value.kind() == "identifier" => Held::Name(self.text(value)),
            _ => return,
        };
        let origin = Origin {
            held,
            scope,
            position: value.start_byte(),
            line: value.start_position().row + 1,
        };
        self.origins.insert((target, self.text(name)), origin);
    }

    /// The initial value of `name`, if nothing can have replaced it before a
    /// call at `position` in `scope`.
    fn held(
        &self,
        scope: usize,
        position: usize,
        name: &str,
        writes: &Writes<'_>,
    ) -> Option<&Origin> {
        let (declared, Binding::Value) = self.lookup(scope, name)? else {
            return None;
        };
        // Such as `from os import *` bringing the same name.
        if writes.contains_key(&(Some(declared), name))
            || self
                .frontend
                .may_be_replaced(self, declared, scope, position, name)
        {
            return None;
        }
        self.origins
            .get(&(declared, name.to_owned()))
            .filter(|origin| declared != scope || origin.position < position)
    }

    /// The class that `name` refers to, unless it may have changed.
    fn class_named(
        &self,
        scope: usize,
        position: usize,
        name: &str,
        writes: &Writes<'_>,
    ) -> Option<usize> {
        let (declared, Binding::Class(node)) = self.lookup(scope, name)? else {
            return None;
        };
        let changed = writes.contains_key(&(Some(declared), name))
            || self
                .frontend
                .used_too_early(self, declared, scope, position, name);
        (!changed).then_some(node)
    }

    /// The function a variable stands for, and the line that gives it to the
    /// variable: `handler = load; handler()`.
    pub(super) fn through_alias(
        &self,
        mut scope: usize,
        mut position: usize,
        name: &str,
        writes: &Writes<'_>,
    ) -> Option<(usize, Option<usize>)> {
        let mut name = name;
        let mut line = None;
        for _ in 0..MAX_STEPS {
            let origin = self.held(scope, position, name, writes)?;
            let Held::Name(next) = &origin.held else {
                return None;
            };
            line = line.or(Some(origin.line));
            (scope, position, name) = (origin.scope, origin.position, next);
            match self.lookup(scope, name)? {
                (declared, Binding::Function(id)) => {
                    let changed = writes.contains_key(&(Some(declared), name))
                        || self
                            .frontend
                            .used_too_early(self, declared, scope, position, name);
                    return (!changed).then_some((id, line));
                }
                (_, Binding::Value) => {}
                _ => return None,
            }
        }
        None
    }

    /// The class of the object held by `name`, and the line that builds it:
    /// `store = Store(); store.add()`.
    pub(super) fn instance_class(
        &self,
        scope: usize,
        position: usize,
        name: &str,
        writes: &Writes<'_>,
    ) -> Option<(usize, Option<usize>)> {
        let origin = self.held(scope, position, name, writes)?;
        match &origin.held {
            Held::InstanceOf(class) => self
                .class_named(origin.scope, origin.position, class, writes)
                .map(|node| (node, Some(origin.line))),
            Held::Name(_) => None,
        }
    }

    pub(super) fn base_class(&self, class: usize, writes: &Writes<'_>) -> Option<usize> {
        let &(scope, position, ref name) = self.bases.get(&class)?;
        self.class_named(scope, position, name, writes)
    }

    /// The member was given another value, so calls to it lead who knows where.
    pub(super) fn shadow(&mut self, container: usize, name: String, is_static: bool) {
        self.members.insert((container, name, is_static), None);
    }

    /// A method of `container` or, failing that, of the classes it extends.
    /// Property values can change at run time, so members are never certain.
    pub(super) fn member(
        &self,
        mut container: usize,
        property: &str,
        is_static: bool,
        label: String,
        writes: &Writes<'_>,
    ) -> (CallTarget, Option<Reason>) {
        let mut why = Why::NoSuchMethod;
        let mut inherited = false;
        for _ in 0..MAX_STEPS {
            match self
                .members
                .get(&(container, property.to_owned(), is_static))
            {
                Some(&Some(id)) => {
                    let why = if inherited {
                        Why::InheritedMember
                    } else {
                        Why::Member
                    };
                    return (CallTarget::Local(id), Some(why.into()));
                }
                // Defined twice.
                Some(None) => {
                    why = Why::SeveralMethods;
                    break;
                }
                None => match self.base_class(container, writes) {
                    Some(base) => {
                        container = base;
                        inherited = true;
                    }
                    None => break,
                },
            }
        }
        (CallTarget::Unknown(Some(label)), Some(why.into()))
    }
}
