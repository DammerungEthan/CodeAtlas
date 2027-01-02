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

/// What keeps a relationship from being resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    SyntaxErrors,
    /// The name is given another value somewhere.
    Reassigned,
    /// A wildcard import or the like may have replaced the function.
    MayBeReplaced,
    Decorated,
    /// The function reaches the name by assignment, not by declaration.
    AssignedLater,
    ThroughVariable,
    /// A method that could be changed at run time.
    Member,
    InheritedMember,
    /// A method of the class the variable was built from.
    BuiltObject,
    /// A derived class may provide its own.
    Virtual,
    /// One of several definitions with this name, chosen by the arguments.
    Overload,
    /// Part of the class or one of its bases is not in view.
    IncompleteClass,

    NotDefinedHere,
    Imported,
    UsedTooEarly,
    ValueCall,
    DeclaredTwice,
    Dynamic,
    Path,
    NoSuchMethod,
    SeveralMethods,
    UnknownReceiver,
    UnknownType,
    NoOverload,
    NoDefinition,

    /// The value is only one of those that may arrive.
    OneOfSeveralValues,
    /// The variable is written more than once.
    SeveralWrites,
}

impl fmt::Display for Why {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::SyntaxErrors => tr(
                "the file has syntax errors that may hide declarations",
                "el archivo tiene errores de sintaxis que pueden ocultar declaraciones",
            ),
            Self::Reassigned => tr(
                "the name is given another value",
                "el nombre recibe otro valor",
            ),
            Self::MayBeReplaced => tr(
                "something such as a wildcard import may replace the function",
                "algo, como una importación con *, puede sustituir la función",
            ),
            Self::Decorated => tr(
                "a decorator may replace the function",
                "un decorador puede sustituir la función",
            ),
            Self::AssignedLater => tr(
                "the function is assigned to the name after declaring it",
                "la función se asigna al nombre después de declararlo",
            ),
            Self::ThroughVariable => tr(
                "called through a variable that holds the function",
                "se llama mediante una variable que guarda la función",
            ),
            Self::Member => tr(
                "a method can be replaced while the program runs",
                "un método puede sustituirse durante la ejecución",
            ),
            Self::InheritedMember => tr(
                "the method is inherited from a base class",
                "el método se hereda de una clase base",
            ),
            Self::BuiltObject => tr(
                "the class is taken from how the object was built",
                "la clase se deduce de cómo se construyó el objeto",
            ),
            Self::Virtual => tr(
                "a derived class may override the method",
                "una clase derivada puede redefinir el método",
            ),
            Self::Overload => tr(
                "one overload chosen from several by the arguments",
                "sobrecarga elegida entre varias según los argumentos",
            ),
            Self::IncompleteClass => tr(
                "part of the class or of its bases is not available",
                "falta parte de la clase o de sus bases",
            ),
            Self::NotDefinedHere => tr(
                "nothing here defines this name",
                "nada de lo analizado define este nombre",
            ),
            Self::Imported => tr("comes from an import", "viene de una importación"),
            Self::UsedTooEarly => tr(
                "called before the name exists",
                "se llama antes de que el nombre exista",
            ),
            Self::ValueCall => tr(
                "the name holds a value that cannot be followed, such as a parameter",
                "el nombre guarda un valor que no se puede seguir, como un parámetro",
            ),
            Self::DeclaredTwice => tr(
                "the name is declared more than once",
                "el nombre se declara más de una vez",
            ),
            Self::Dynamic => tr(
                "what is called is computed while the program runs",
                "lo que se llama se calcula durante la ejecución",
            ),
            Self::Path => tr(
                "dotted paths are not followed",
                "las rutas con puntos no se siguen",
            ),
            Self::NoSuchMethod => tr(
                "no method with this name was found in the class or object",
                "no se encontró un método con este nombre en la clase u objeto",
            ),
            Self::SeveralMethods => tr(
                "the method is defined or assigned more than once",
                "el método se define o se asigna más de una vez",
            ),
            Self::UnknownReceiver => tr(
                "the object it is called on is unknown",
                "no se sabe sobre qué objeto se llama",
            ),
            Self::UnknownType => tr(
                "the type of the object cannot be established",
                "no se puede determinar el tipo del objeto",
            ),
            Self::NoOverload => tr(
                "no single definition fits the arguments",
                "ninguna definición única encaja con los argumentos",
            ),
            Self::NoDefinition => tr(
                "declared, but its body is not in what was analyzed",
                "declarada, pero su cuerpo no está en lo analizado",
            ),
            Self::OneOfSeveralValues => tr(
                "it is only one of the values that may arrive",
                "es solo uno de los valores que pueden llegar",
            ),
            Self::SeveralWrites => tr(
                "the variable is written more than once",
                "la variable se escribe más de una vez",
            ),
        })
    }
}

/// Why a relationship is not resolved, and the line that shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reason {
    pub why: Why,
    pub line: Option<usize>,
}

impl From<Why> for Reason {
    fn from(why: Why) -> Self {
        Self { why, line: None }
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
    /// Present exactly when the confidence is not `Resolved`.
    pub reason: Option<Reason>,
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

/// Which parameter of the receiver an argument goes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Passed {
    Position(usize),
    Keyword(String),
    /// After a spread argument, positions cannot be counted.
    Unknown,
}

/// A value that a function hands back to whoever calls it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Returned {
    pub function: usize,
    pub from: ReturnedFrom,
    pub confidence: Confidence,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReturnedFrom {
    /// One of the function's own parameters.
    Parameter(String),
    /// The result of a call, as an index into `Analysis::calls`.
    Call(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Flow {
    pub kind: FlowKind,
    /// The parameter the value comes from, for `FlowKind::Parameter`.
    pub parameter: Option<String>,
    /// Where the value goes in, for values passed as arguments.
    pub argument: Option<Passed>,
    pub variable: Option<String>,
    pub location: SourceLocation,
    pub confidence: Confidence,
    pub reason: Option<Reason>,
}
