//! Static analysis of JavaScript, Python and C++ source. Analyzed code is never executed.

mod calls;
mod cpp;
mod data_flow;
mod frontend;
mod functions;
mod parser;
mod python;
mod source_location;

pub use parser::{
    Analysis, AnalyzeError, Language, SyntaxIssue, analyze, analyze_with_headers,
    analyze_with_language,
};
pub use source_location::SourceLocation;
