//! Static analysis of JavaScript source. Analyzed code is never executed.

mod calls;
mod functions;
mod parser;
mod source_location;

pub use parser::{Analysis, AnalyzeError, SyntaxIssue, analyze};
pub use source_location::SourceLocation;
