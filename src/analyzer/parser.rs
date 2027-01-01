//! Tree-sitter integration and syntax error reporting.

use std::fmt;

use tree_sitter::{Node, Parser};

use super::{SourceLocation, calls, cpp, functions, python};
use crate::models::{CallSite, Flow, FunctionInfo};

/// Upper bound on reported syntax errors, to keep broken files readable.
const MAX_SYNTAX_ISSUES: usize = 50;

/// The grammar used to analyze a source file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    JavaScript,
    Python,
    Cpp,
}

impl Language {
    /// Detects Python and C++ by extension. Other files are read as JavaScript.
    pub fn from_path(path: &std::path::Path) -> Self {
        let extension = path.extension().and_then(|extension| extension.to_str());
        match extension.map(str::to_ascii_lowercase).as_deref() {
            Some("py") => Self::Python,
            Some("cpp" | "cc" | "cxx" | "c++" | "hpp" | "hh" | "hxx" | "h++" | "h") => Self::Cpp,
            _ => Self::JavaScript,
        }
    }

    fn grammar(self) -> tree_sitter::Language {
        match self {
            Self::JavaScript => tree_sitter_javascript::LANGUAGE.into(),
            Self::Python => tree_sitter_python::LANGUAGE.into(),
            Self::Cpp => tree_sitter_cpp::LANGUAGE.into(),
        }
    }
}

#[derive(Debug, Default)]
pub struct Analysis {
    /// Functions in source order; `FunctionInfo::id` is the index here.
    pub functions: Vec<FunctionInfo>,
    /// Call expressions in source order.
    pub calls: Vec<CallSite>,
    /// Values moving between calls, in source order.
    pub flows: Vec<Flow>,
    /// Empty when the file parsed cleanly. Otherwise the analysis is partial.
    pub syntax_issues: Vec<SyntaxIssue>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyntaxIssue {
    pub message: String,
    pub location: SourceLocation,
}

#[derive(Debug)]
pub enum AnalyzeError {
    Grammar(tree_sitter::LanguageError),
    NoTree,
}

impl fmt::Display for AnalyzeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Grammar(error) => write!(f, "Could not load the syntax grammar: {error}"),
            Self::NoTree => write!(f, "The parser did not produce a syntax tree."),
        }
    }
}

impl std::error::Error for AnalyzeError {}

/// Analyze JavaScript source. Kept for existing library callers.
pub fn analyze(source: &str) -> Result<Analysis, AnalyzeError> {
    analyze_with_language(source, Language::JavaScript)
}

/// Analyze source using the selected grammar without executing it.
pub fn analyze_with_language(source: &str, language: Language) -> Result<Analysis, AnalyzeError> {
    let mut parser = Parser::new();
    parser
        .set_language(&language.grammar())
        .map_err(AnalyzeError::Grammar)?;
    let tree = parser.parse(source, None).ok_or(AnalyzeError::NoTree)?;
    let root = tree.root_node();

    let mut analysis = Analysis::default();
    let mut collector = calls::Collector::new(source, language);
    // Iterative pre-order walk: deeply nested input must not overflow the stack.
    let mut cursor = root.walk();
    // Depth of the outermost ERROR node we are currently inside, if any.
    let mut error_depth: Option<usize> = None;
    // Tracked here because `TreeCursor::depth` is linear in the depth.
    let mut depth = 0usize;
    loop {
        let node = cursor.node();
        if node.is_error() || node.is_missing() {
            if analysis.syntax_issues.len() < MAX_SYNTAX_ISSUES && error_depth.is_none() {
                analysis.syntax_issues.push(issue(node));
            }
            if node.is_error() {
                error_depth.get_or_insert(depth);
            }
        }
        let id = analysis.functions.len();
        let partial = node.has_error() || error_depth.is_some();
        let mut function_id = None;
        let function = match language {
            Language::JavaScript => functions::extract(node, source, id),
            Language::Python => python::extract(node, source, id),
            Language::Cpp => cpp::extract(node, source, id),
        };
        if let Some(mut function) = function {
            function.partial = partial;
            function_id = Some(id);
            analysis.functions.push(function);
        }
        collector.enter(node, depth, function_id);

        if cursor.goto_first_child() {
            depth += 1;
            continue;
        }
        loop {
            collector.leave(depth);
            if error_depth == Some(depth) {
                error_depth = None;
            }
            if cursor.goto_next_sibling() {
                break;
            }
            if !cursor.goto_parent() {
                let has_errors = !analysis.syntax_issues.is_empty();
                (analysis.calls, analysis.flows) =
                    collector.finish(has_errors, &mut analysis.functions);
                return Ok(analysis);
            }
            depth -= 1;
        }
    }
}

fn issue(node: Node<'_>) -> SyntaxIssue {
    let message = if node.is_missing() {
        format!("Missing `{}`", node.kind())
    } else {
        "Syntax error".to_owned()
    };
    SyntaxIssue {
        message,
        location: SourceLocation::of(node),
    }
}
